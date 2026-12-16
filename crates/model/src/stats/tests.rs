use super::*;

fn times(idle: u64, kernel: u64, user: u64) -> CpuTimes {
    CpuTimes { idle, kernel, user }
}

fn cpu(times: CpuTimes) -> Reading {
    Reading {
        cpu: Some(times),
        ..Reading::default()
    }
}

fn traffic(received: u64, sent: u64) -> Reading {
    Reading {
        traffic: Some(Traffic { received, sent }),
        ..Reading::default()
    }
}

const GIB_BYTES: u64 = 1 << 30;

#[test]
fn usage_counts_kernel_time_net_of_idle() {
    let before = times(1_000, 2_000, 500);
    // 100 idle, 200 kernel of which 100 idle, 100 user: 200 busy of 300.
    let after = times(1_100, 2_200, 600);
    let usage = cpu_usage(before, after).unwrap();
    assert!((usage - 2.0 / 3.0).abs() < 1e-6);
}

#[test]
fn usage_without_time_passing_is_unknown() {
    let same = times(10, 20, 30);
    assert_eq!(cpu_usage(same, same), None);
}

#[test]
fn usage_stays_in_range() {
    // Idle reported ahead of kernel time, as a racy read can.
    assert_eq!(cpu_usage(times(0, 0, 0), times(500, 100, 0)), Some(0.0));
    assert_eq!(cpu_usage(times(0, 0, 0), times(0, 100, 100)), Some(1.0));
}

#[test]
fn history_keeps_the_newest_in_order() {
    let mut history = History::default();
    for i in 0..CAPACITY + 5 {
        history.push(i as f32);
    }
    let values: Vec<f32> = history.values().collect();
    assert_eq!(values.len(), CAPACITY);
    assert_eq!(values[0], 5.0);
    assert_eq!(values[CAPACITY - 1], (CAPACITY + 4) as f32);
    assert!(values.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn ceiling_sits_above_the_peak_within_bounds() {
    let mut history = History::default();
    assert_eq!(history.ceiling(), 0.25);
    history.push(0.05);
    assert_eq!(history.ceiling(), 0.25);
    history.push(0.6);
    assert!((history.ceiling() - 0.75).abs() < 1e-6);
    history.push(0.95);
    assert_eq!(history.ceiling(), 1.0);
}

#[test]
fn amounts_read_like_droppy() {
    let memory = Capacity {
        total: 24 * GIB_BYTES,
        available: 24 * GIB_BYTES - (144 * GIB_BYTES) / 10,
    };
    assert_eq!(memory.amount(), "14.4 / 24 GB");
    assert_eq!(percent(memory.load()), "60");
    // Windows reports a little under the installed amount.
    let reserved = Capacity {
        total: 32 * GIB_BYTES - GIB_BYTES / 8,
        available: 16 * GIB_BYTES,
    };
    assert_eq!(reserved.amount(), "15.9 / 32 GB");
    let disk = Capacity {
        total: 512 * GIB_BYTES,
        available: 300 * GIB_BYTES,
    };
    assert_eq!(disk.amount(), "212 / 512 GB");
    // A "2 TB" drive holds a little under two binary terabytes.
    let big = Capacity {
        total: 2_000_000_000_000,
        available: 600 * GIB_BYTES,
    };
    assert_eq!(big.amount(), "1.2 / 2 TB");
}

#[test]
fn empty_capacity_is_unloaded() {
    let empty = Capacity {
        total: 0,
        available: 0,
    };
    assert_eq!(empty.load(), 0.0);
}

#[test]
fn strain_rises_near_full() {
    assert_eq!(strain(0.5), Strain::Calm);
    assert_eq!(strain(0.8), Strain::High);
    assert_eq!(strain(0.95), Strain::Full);
}

#[test]
fn percent_rounds_and_clamps() {
    assert_eq!(percent(0.314), "31");
    assert_eq!(percent(0.996), "100");
    assert_eq!(percent(1.5), "100");
    assert_eq!(percent(-0.2), "0");
}

#[test]
fn speeds_keep_two_or_three_figures() {
    assert_eq!(speed(0.0), "0 KB/s");
    assert_eq!(speed(300.0), "0 KB/s");
    assert_eq!(speed(84.0 * KIB), "84 KB/s");
    assert_eq!(speed(999.7 * KIB), "1.0 MB/s");
    assert_eq!(speed(1.23 * KIB * KIB), "1.2 MB/s");
    assert_eq!(speed(12.4 * KIB * KIB), "12 MB/s");
    assert_eq!(speed(2.5 * KIB * KIB * KIB), "2.5 GB/s");
}

#[test]
fn network_ceiling_follows_the_fastest_way_over_a_floor() {
    let (mut down, mut up) = (History::default(), History::default());
    assert_eq!(network_ceiling(&down, &up), QUIET);
    down.push(1_000.0);
    up.push(2_000.0);
    assert_eq!(network_ceiling(&down, &up), QUIET, "chatter stays low");
    down.push(1_000_000.0);
    assert!((network_ceiling(&down, &up) - 1_150_000.0).abs() < 1.0);
}

#[test]
fn net_dev_reads_each_interface() {
    let text = "Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:  123456     100    0    0    0     0          0         0   123456     100    0    0    0     0       0          0
wlp2s0: 9876543   5000    0    0    0     0          0         0  1234567    4000    0    0    0     0       0          0
";
    let interfaces: Vec<_> = net_dev(text).collect();
    assert_eq!(
        interfaces,
        [
            (
                "lo",
                Traffic {
                    received: 123_456,
                    sent: 123_456
                }
            ),
            (
                "wlp2s0",
                Traffic {
                    received: 9_876_543,
                    sent: 1_234_567
                }
            ),
        ]
    );
}

#[test]
fn first_sample_is_a_baseline() {
    let start = Instant::now();
    let mut stats = Stats::default();
    assert_eq!(stats.next_sample(start), Duration::ZERO);
    let memory = Capacity {
        total: 100,
        available: 40,
    };
    let first = Reading {
        memory: Some(memory),
        ..cpu(times(0, 0, 0))
    };
    stats.sample(first, start);
    assert_eq!(stats.cpu(), None);
    assert_eq!(stats.memory(), Some(memory));
    assert_eq!(stats.next_sample(start), INTERVAL);

    stats.sample(cpu(times(50, 100, 100)), start + INTERVAL);
    assert_eq!(stats.cpu(), Some(0.75));
    assert_eq!(stats.cpu_history().values().count(), 1);
    assert_eq!(stats.memory(), Some(memory), "a missed read keeps the last");
}

#[test]
fn reopening_keeps_the_last_values_and_rebases() {
    let start = Instant::now();
    let mut stats = Stats::default();
    stats.sample(cpu(times(0, 0, 0)), start);
    stats.sample(cpu(times(50, 100, 100)), start + INTERVAL);
    let reopened = start + Duration::from_secs(60);
    assert_eq!(stats.next_sample(reopened), Duration::ZERO);
    // A minute of idling while put away must not read as the new usage.
    stats.sample(cpu(times(10_000, 10_100, 100)), reopened);
    assert_eq!(stats.cpu(), Some(0.75));
    assert_eq!(stats.cpu_history().values().count(), 1);
    stats.sample(cpu(times(10_100, 10_200, 100)), reopened + INTERVAL);
    assert_eq!(stats.cpu(), Some(0.0));
    assert_eq!(stats.cpu_history().values().count(), 2);
}

#[test]
fn failed_read_keeps_the_previous_baseline() {
    let start = Instant::now();
    let mut stats = Stats::default();
    stats.sample(cpu(times(0, 0, 0)), start);
    stats.sample(Reading::default(), start + INTERVAL);
    stats.sample(cpu(times(100, 200, 0)), start + INTERVAL * 2);
    assert_eq!(stats.cpu(), Some(0.5));
}

#[test]
fn failing_reads_still_wait_an_interval() {
    let start = Instant::now();
    let mut stats = Stats::default();
    stats.sample(cpu(times(0, 0, 0)), start);
    let later = start + Duration::from_secs(10);
    stats.sample(Reading::default(), later);
    assert_eq!(stats.next_sample(later), INTERVAL);
}

#[test]
fn speed_is_measured_over_the_time_between_samples() {
    let start = Instant::now();
    let mut stats = Stats::default();
    stats.sample(traffic(1_000, 500), start);
    assert_eq!(stats.rate(), None);
    stats.sample(traffic(4_000, 1_500), start + Duration::from_secs(2));
    assert_eq!(
        stats.rate(),
        Some(Rate {
            down: 1_500.0,
            up: 500.0
        })
    );
    let (down, up) = stats.network_history();
    assert_eq!(down.values().collect::<Vec<_>>(), [1_500.0]);
    assert_eq!(up.values().collect::<Vec<_>>(), [500.0]);
    // An interface went away: its bytes leave the totals.
    stats.sample(traffic(100, 100), start + Duration::from_secs(3));
    assert_eq!(stats.rate(), Some(Rate::default()));
}

#[test]
fn speed_after_a_break_starts_over() {
    let start = Instant::now();
    let mut stats = Stats::default();
    stats.sample(traffic(0, 0), start);
    stats.sample(traffic(1_000, 1_000), start + INTERVAL);
    let reopened = start + Duration::from_secs(60);
    stats.sample(traffic(9_000_000, 9_000_000), reopened);
    assert_eq!(
        stats.rate(),
        Some(Rate {
            down: 1_000.0,
            up: 1_000.0
        }),
        "a minute's bytes are not a second's"
    );
}
