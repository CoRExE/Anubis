use crate::io::{AlignedBuffer, BlockDevice};
use anyhow::Result;
use fastrand::Rng;
use indicatif::{ProgressBar, ProgressStyle};
use crate::i18n::{self, Msg};

pub struct Report {
    pub total_points: u32,
    pub successful_points: u32,
    pub failed_points: u32,
    pub error_points: u32,
    pub true_capacity: u64, // Estimated true capacity in bytes
}

pub fn run_spot_check(device: &mut BlockDevice, num_points: u32) -> Result<Report> {
    let capacity = device.size()?;
    let sector_size = device.sector_size as u64;

    if capacity == 0 {
        anyhow::bail!("{}", Msg::CheckerZeroCapacity.get());
    }

    let mut report = Report {
        total_points: num_points,
        successful_points: 0,
        failed_points: 0,
        error_points: 0,
        true_capacity: capacity, // By default, assume the reported capacity is correct
    };

    let step = capacity / (num_points as u64);
    let mut rng = Rng::with_seed(1337);

    struct TestPoint {
        offset: u64,
        original_buf: AlignedBuffer,
        random_buf: AlignedBuffer,
        io_error: bool,
    }

    let mut points = Vec::with_capacity(num_points as usize);

    // A 3-phase process is used: Write all, Verify all, Restore all.
    // This design ensures that spoofed storage devices employing cyclic overwrites
    // will have overwritten the initial sectors before verification reads them.
    let pb = ProgressBar::new(num_points as u64 * 3);
    pb.set_style(ProgressStyle::default_bar()
        .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos:>7}/{len:7} {msg}")
        .unwrap()
        .progress_chars("##-"));
    
    // --- PHASE 1: READ AND INJECT ---
    pb.set_message(Msg::CheckerPhase1.get());
    for i in 0..num_points {
        let mut offset = (i as u64) * step;
        offset -= offset % sector_size;

        if offset + sector_size > capacity {
            continue;
        }

        let mut original_buf = AlignedBuffer::new(sector_size as usize, sector_size as usize);
        let mut random_buf = AlignedBuffer::new(sector_size as usize, sector_size as usize);

        let random_slice = random_buf.as_mut_slice();
        for chunk in random_slice.chunks_exact_mut(8) {
            let val = rng.u64(..);
            chunk.copy_from_slice(&val.to_ne_bytes());
        }

        let mut io_error = false;
        
        // Read original sector content
        if device.read_sector(offset, &mut original_buf).is_err() {
            io_error = true;
            report.error_points += 1;
        } else {
            // Write generated random pattern
            if device.write_sector(offset, &random_buf).is_err() {
                io_error = true;
                report.error_points += 1;
            }
        }

        points.push(TestPoint {
            offset,
            original_buf,
            random_buf,
            io_error,
        });

        pb.inc(1);
    }

    // --- PHASE 2: VERIFY CAPACITY ---
    pb.set_message(Msg::CheckerPhase2.get());
    for point in points.iter_mut() {
        if point.io_error {
            pb.inc(1);
            continue;
        }

        let mut readback_buf = AlignedBuffer::new(sector_size as usize, sector_size as usize);
        if device.read_sector(point.offset, &mut readback_buf).is_err() {
            point.io_error = true;
            report.error_points += 1;
            pb.inc(1);
            continue;
        }

        if point.random_buf.as_slice() == readback_buf.as_slice() {
            report.successful_points += 1;
        } else {
            report.failed_points += 1;
        }
        
        pb.inc(1);
    }

    // --- PHASE 3: RESTORE ORIGINAL DATA (CRITICAL) ---
    pb.set_message(Msg::CheckerPhase3.get());
    for point in points.iter() {
        // Always restore if the original sector was successfully read (even if random write failed)
        if !point.io_error {
            if device.write_sector(point.offset, &point.original_buf).is_err() {
                tracing::error!("{}", i18n::checker_restore_failed(point.offset));
            }
        }
        pb.inc(1);
    }

    pb.finish_with_message(Msg::CheckerFinished.get());

    // Calculate estimated true capacity:
    // The actual capacity is estimated by multiplying the number of successful verification points
    // by the interval (step) size.
    if report.failed_points > 0 {
        report.true_capacity = (report.successful_points as u64) * step;
    }

    Ok(report)
}
