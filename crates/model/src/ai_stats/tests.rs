use super::lines::unix;
use super::*;

const NOON: &str = "2026-12-02T12:00:00.000Z";

fn claude_line(id: &str, stamp: &str, model: &str, input: u64, output: u64) -> String {
    format!(
        r#"{{"type":"assistant","timestamp":"{stamp}","message":{{"id":"{id}","model":"{model}","content":[{{"type":"text","text":"hi"}}],"usage":{{"input_tokens":{input},"output_tokens":{output},"cache_creation_input_tokens":1000000,"cache_read_input_tokens":1000000,"cache_creation":{{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":1000000}}}}}}}}"#
    )
}

#[test]
fn a_claude_reply_counts_once_at_api_prices() {
    let mut ledger = Ledger::new(0);
    let mut transcript = Transcript::new(Tool::Claude);
    let reply = claude_line("msg_1", NOON, "claude-opus-5-5", 1_000_000, 0);
    ledger.read(&mut transcript, 1, &reply);
    ledger.read(&mut transcript, 1, &reply);
    ledger.read(
        &mut transcript,
        1,
        r#"{"type":"user","message":{"content":"hi"}}"#,
    );
    let today = ledger.today(unix(NOON).unwrap());
    let summary = ledger.summary(Period::Today, today, &Prices::default());
    assert_eq!(summary.tokens().total(), 3_000_000);
    assert_eq!(summary.tokens().codex, 0);
    // 1M input at $4, 1M one-hour cache writes at $8, 1M cache reads at $0.20.
    assert!((summary.cost() - 12.2).abs() < 1e-9, "{}", summary.cost());
    assert_eq!(summary.sessions(), 1);
}

#[test]
fn codex_turns_take_the_model_of_their_context_and_report_limits() {
    let mut ledger = Ledger::new(0);
    let mut transcript = Transcript::new(Tool::Codex);
    ledger.read(
        &mut transcript,
        7,
        r#"{"timestamp":"2026-12-02T12:00:00Z","type":"turn_context","payload":{"model":"gpt-6-luna"}}"#,
    );
    let count = |minute: u32, input: u64, cached: u64, output: u64, used: f64| {
        format!(
            r#"{{"timestamp":"2026-12-02T12:{minute:02}:00Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{output}}}}},"rate_limits":{{"primary":{{"used_percent":{used},"window_minutes":300,"resets_at":1796240000}},"secondary":{{"used_percent":120.0,"window_minutes":10080,"resets_at":1796700000}}}}}}}}"#
        )
    };
    ledger.read(&mut transcript, 7, &count(1, 1000, 600, 50, 40.0));
    // Only the limits moved: the same total again adds nothing.
    ledger.read(&mut transcript, 7, &count(2, 1000, 600, 50, 42.0));
    let today = ledger.today(unix(NOON).unwrap());
    let summary = ledger.summary(Period::Today, today, &Prices::default());
    assert_eq!((summary.tokens().codex, summary.cost()), (1050, 0.0));
    ledger.read(&mut transcript, 7, &count(3, 1500, 700, 80, 42.0));
    assert_eq!(
        ledger
            .summary(Period::Today, today, &Prices::default())
            .tokens()
            .codex,
        1050 + 530
    );
    // Prices fetched after the lines were read still price them: 800 uncached input at
    // $1, 700 cached at $0.10 and 80 out at $10 per million.
    let prices = Prices::from_litellm(
        r#"{"gpt-6-luna": {"litellm_provider": "openai", "input_cost_per_token": 1e-06,
            "output_cost_per_token": 1e-05, "cache_read_input_token_cost": 1e-07}}"#,
    )
    .unwrap();
    let priced = ledger.summary(Period::Today, today, &prices);
    assert!(
        (priced.codex.cost - 0.00167).abs() < 1e-12,
        "{}",
        priced.codex.cost
    );
    assert!((priced.cache_savings - 0.00063).abs() < 1e-12);
    assert_eq!(priced.usage().cache_read, 700);
    let limits = ledger.limits(1_796_233_925);
    assert_eq!(limits.len(), 2);
    assert_eq!(
        (limits[0].label(), limits[0].used),
        ("5h".to_string(), 42.0)
    );
    assert_eq!(
        (limits[1].label(), limits[1].used),
        ("Week".to_string(), 100.0)
    );
    let week = ledger.limits(1_796_300_000);
    assert_eq!(week.len(), 1, "the 5h window has reset");
    assert_eq!(week[0].label(), "Week");
    assert!(ledger.limits(1_796_800_000).is_empty(), "all reset since");
}

#[test]
fn time_worked_merges_agents_and_skips_breaks() {
    let mut ledger = Ledger::new(0);
    let mut one = Transcript::new(Tool::Claude);
    let mut two = Transcript::new(Tool::Claude);
    let at = |minute: u32| format!("2026-12-02T12:{minute:02}:00Z");
    for (i, minute) in [0, 2, 4, 30, 31].into_iter().enumerate() {
        let line = claude_line(&format!("a{i}"), &at(minute), "claude-opus-5-5", 1, 1);
        ledger.read(&mut one, 1, &line);
    }
    // A second agent at the same moments adds no time.
    for (i, minute) in [2, 4].into_iter().enumerate() {
        let line = claude_line(&format!("b{i}"), &at(minute), "claude-opus-5-5", 1, 1);
        ledger.read(&mut two, 2, &line);
    }
    let today = ledger.today(unix(NOON).unwrap());
    let summary = ledger.summary(Period::Today, today, &Prices::default());
    assert_eq!(
        summary.minutes,
        2 + 2 + 5 + 1,
        "the 26-minute gap counts five"
    );
    assert_eq!(summary.sessions(), 2);
}

#[test]
fn days_start_at_local_midnight_and_streaks_count_back() {
    // Five hours behind UTC: 03:00Z on the 3rd is still the 2nd.
    let mut ledger = Ledger::new(-5 * 3600);
    let mut transcript = Transcript::new(Tool::Claude);
    let days = ["2026-11-29", "2026-12-01", "2026-12-02", "2026-12-03"];
    for (i, day) in days.iter().enumerate() {
        let line = claude_line(&format!("m{i}"), &format!("{day}T03:00:00Z"), "x", 5, 5);
        ledger.read(&mut transcript, 1, &line);
    }
    let dec_2 = ledger.today(unix("2026-12-02T20:00:00Z").unwrap());
    assert_eq!(ledger.today(unix("2026-12-03T03:00:00Z").unwrap()), dec_2);
    assert_eq!(ledger.streak(dec_2), 3, "today has work; the 29th has none");
    assert_eq!(ledger.streak(dec_2 + 1), 3, "tomorrow isn't over yet");
    assert_eq!(ledger.streak(dec_2 + 2), 0);
    // Each line carries 2M cached tokens beside its 10.
    assert_eq!(
        ledger
            .summary(Period::Week, dec_2, &Prices::default())
            .tokens()
            .total(),
        4 * 2_000_010
    );
    assert_eq!(
        ledger
            .summary(Period::Today, dec_2 - 1, &Prices::default())
            .tokens()
            .total(),
        2_000_010
    );
}

#[test]
fn the_report_splits_each_day_by_agent_and_ends_today() {
    let mut ledger = Ledger::new(0);
    let mut claude = Transcript::new(Tool::Claude);
    let mut codex = Transcript::new(Tool::Codex);
    for (i, day) in ["2026-12-01", "2026-12-02"].iter().enumerate() {
        let line = claude_line(&format!("m{i}"), &format!("{day}T12:00:00Z"), "x", 5, 5);
        ledger.read(&mut claude, 1, &line);
    }
    ledger.read(
        &mut codex,
        2,
        r#"{"timestamp":"2026-12-02T13:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":70,"cached_input_tokens":0,"output_tokens":30}}}}"#,
    );
    let report = ledger.report(unix("2026-12-02T20:00:00Z").unwrap(), &Prices::default());
    assert_eq!(report.daily.len(), WINDOW_DAYS as usize);
    let today = report.daily[WINDOW_DAYS as usize - 1].tokens;
    assert_eq!((today.claude, today.codex), (2_000_010, 100));
    let yesterday = report.daily[WINDOW_DAYS as usize - 2].tokens;
    assert_eq!((yesterday.claude, yesterday.codex), (2_000_010, 0));
    assert_eq!(report.daily[0], Daily::default());
    let summary = report.summary(Period::Today);
    assert_eq!(summary.tokens(), today);
    assert_eq!((summary.claude.sessions, summary.codex.sessions), (1, 1));
}

#[test]
fn a_limit_knows_what_is_left_and_when_it_resets() {
    let limit = Limit {
        used: 30.0,
        window_minutes: 300,
        resets_at: 10_000,
    };
    assert_eq!(limit.left(), 0.7);
    assert_eq!(limit.time_left(10_000 - 9_000), 0.5);
    assert_eq!(limit.time_left(20_000), 0.0, "past its reset");
    assert_eq!(limit.resets_in(4_000), 6_000);
    assert_eq!(limit.resets_in(20_000), 0);
    let over = Limit {
        used: 120.0,
        ..limit
    };
    assert_eq!(over.left(), 0.0);
}

#[test]
fn card_figures() {
    assert_eq!(tokens(950), "950");
    assert_eq!(tokens(12_400), "12.4K");
    assert_eq!(tokens(3_140_000), "3.1M");
    assert_eq!(dollars(0.4249), "$0.42");
    assert_eq!(dollars(1204.4), "$1,204");
    assert_eq!(dollars(1_234_567.0), "$1,234,567");
    assert_eq!(worked(25), "25m");
    assert_eq!(worked(185), "3h 05m");
    assert_eq!(resets_in(20), "1m");
    assert_eq!(resets_in(25 * 60), "25m");
    assert_eq!(resets_in(134 * 60), "2h 14m");
    assert_eq!(resets_in(100 * 3600), "4d 4h");
}
