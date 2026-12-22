use crate::io::{AlignedBuffer, BlockDevice};
use anubis_i18n::t;
use anyhow::Result;
use fastrand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub total_points: u32,
    pub successful_points: u32,
    pub failed_points: u32,
    pub error_points: u32,
    /// Points whose original content could not be written back.
    pub restore_failures: u32,
    pub true_capacity: u64, // Estimated true capacity in bytes
}

/// The three phases of a spot check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Inject,
    Verify,
    Restore,
}

/// Progress events emitted while a spot check runs, so any front-end
/// (CLI progress bar, GUI sector map...) can render it without the checker
/// knowing how it is displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CheckEvent {
    PhaseStarted {
        phase: Phase,
    },
    /// A marker was written at this point (or the point failed with an I/O error).
    Injected {
        index: u32,
        io_error: bool,
    },
    /// The marker was read back: `ok` is false when the device overwrote it.
    Verified {
        index: u32,
        ok: bool,
        io_error: bool,
    },
    Restored {
        index: u32,
        failed: bool,
    },
}

pub fn run_spot_check(
    device: &mut BlockDevice,
    num_points: u32,
    mut on_event: impl FnMut(CheckEvent),
) -> Result<Report> {
    let capacity = device.size()?;
    let sector_size = device.sector_size as u64;

    if capacity == 0 {
        anyhow::bail!("{}", t!("legit.check.zero_capacity"));
    }
    if num_points == 0 {
        anyhow::bail!("{}", t!("legit.check.points_min"));
    }

    let mut report = Report {
        total_points: num_points,
        successful_points: 0,
        failed_points: 0,
        error_points: 0,
        restore_failures: 0,
        true_capacity: capacity, // By default, assume the reported capacity is correct
    };

    let step = capacity / (num_points as u64);
    // A fresh random seed for every run: a fixed pattern could in theory be
    // recognised by a counterfeit controller.
    let mut rng = Rng::new();

    struct TestPoint {
        index: u32,
        offset: u64,
        original_buf: AlignedBuffer,
        random_buf: AlignedBuffer,
        io_error: bool,
        /// The marker really reached the device: it must be restored, whatever
        /// happens during verification.
        written: bool,
    }

    let mut points = Vec::with_capacity(num_points as usize);

    // A 3-phase process is used: Write all, Verify all, Restore all.
    // This design ensures that spoofed storage devices employing cyclic overwrites
    // will have overwritten the initial sectors before verification reads them.

    // --- PHASE 1: READ AND INJECT ---
    on_event(CheckEvent::PhaseStarted {
        phase: Phase::Inject,
    });
    for i in 0..num_points {
        let mut offset = (i as u64) * step;
        offset -= offset % sector_size;

        if offset + sector_size > capacity {
            continue;
        }

        let mut original_buf = AlignedBuffer::new(sector_size as usize, sector_size as usize);
        let mut random_buf = AlignedBuffer::new(sector_size as usize, sector_size as usize);

        for chunk in random_buf.as_mut_slice().chunks_exact_mut(8) {
            chunk.copy_from_slice(&rng.u64(..).to_ne_bytes());
        }

        // Read original sector content, then write the generated random pattern
        let read_ok = device.read_sector(offset, &mut original_buf).is_ok();
        let written = read_ok && device.write_sector(offset, &random_buf).is_ok();
        let io_error = !written;
        if io_error {
            report.error_points += 1;
        }

        on_event(CheckEvent::Injected { index: i, io_error });
        points.push(TestPoint {
            index: i,
            offset,
            original_buf,
            random_buf,
            io_error,
            written,
        });
    }

    // --- PHASE 2: VERIFY CAPACITY ---
    on_event(CheckEvent::PhaseStarted {
        phase: Phase::Verify,
    });
    for point in points.iter_mut() {
        if point.io_error {
            on_event(CheckEvent::Verified {
                index: point.index,
                ok: false,
                io_error: true,
            });
            continue;
        }

        let mut readback_buf = AlignedBuffer::new(sector_size as usize, sector_size as usize);
        if device.read_sector(point.offset, &mut readback_buf).is_err() {
            point.io_error = true;
            report.error_points += 1;
            on_event(CheckEvent::Verified {
                index: point.index,
                ok: false,
                io_error: true,
            });
            continue;
        }

        let ok = point.random_buf.as_slice() == readback_buf.as_slice();
        if ok {
            report.successful_points += 1;
        } else {
            report.failed_points += 1;
        }
        on_event(CheckEvent::Verified {
            index: point.index,
            ok,
            io_error: false,
        });
    }

    // --- PHASE 3: RESTORE ORIGINAL DATA (CRITICAL) ---
    //
    // Restore in REVERSE order. On a counterfeit device two logical offsets A < B
    // can alias the same physical cell X. Phase 1 wrote A's marker into X, then
    // "saved" B's original content — which was in fact A's marker. Restoring in
    // forward order would put A's real data back, then overwrite it with that
    // marker when restoring B. Restoring B first and A last leaves the real
    // data in X.
    on_event(CheckEvent::PhaseStarted {
        phase: Phase::Restore,
    });
    for point in points.iter().rev() {
        // Restore every sector whose marker was written — including those whose
        // read-back failed in phase 2, otherwise the marker would stay on disk.
        let mut failed = false;
        if point.written
            && device
                .write_sector(point.offset, &point.original_buf)
                .is_err()
        {
            tracing::error!(
                "{}",
                t!("legit.check.restore_failed", offset = point.offset)
            );
            failed = true;
            report.restore_failures += 1;
        }
        on_event(CheckEvent::Restored {
            index: point.index,
            failed,
        });
    }

    // Calculate estimated true capacity:
    // The actual capacity is estimated by multiplying the number of successful verification points
    // by the interval (step) size.
    if report.failed_points > 0 {
        report.true_capacity = (report.successful_points as u64) * step;
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file stands for a genuine disk. Skipped where the filesystem has no Direct I/O.
    #[test]
    fn a_genuine_device_passes_and_keeps_its_content() {
        const POINTS: u32 = 64;
        let file = tempfile::NamedTempFile::new().unwrap();
        let content: Vec<u8> = (0..1024 * 1024u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(file.path(), &content).unwrap();
        let Ok(mut device) = BlockDevice::open(file.path().to_str().unwrap()) else {
            println!("no Direct I/O here: skipped");
            return;
        };

        let mut events = Vec::new();
        let report = run_spot_check(&mut device, POINTS, |e| events.push(e)).unwrap();

        assert_eq!(report.successful_points, POINTS);
        assert_eq!(
            (
                report.failed_points,
                report.error_points,
                report.restore_failures
            ),
            (0, 0, 0)
        );
        assert_eq!(report.true_capacity, content.len() as u64);
        // Three phases, and one event per point in each.
        assert_eq!(events.len() as u32, 3 + 3 * POINTS);
        assert_eq!(
            events.last(),
            Some(&CheckEvent::Restored {
                index: 0,
                failed: false
            })
        );
        drop(device);
        assert!(std::fs::read(file.path()).unwrap() == content, "restored");
    }
}
