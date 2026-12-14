use std::fmt::Write;
use std::io::ErrorKind;

pub fn report() -> anyhow::Result<()> {
    let data = match std::fs::read(offhand::history::path()) {
        Ok(data) => data,
        Err(err) if err.kind() == ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(err.into()),
    };
    print!("{}", summarize(&data));
    Ok(())
}

fn summarize(data: &[u8]) -> String {
    let stages = [
        "total",
        "capture",
        "queue",
        "recognition",
        "cleanup",
        "paste",
    ];
    let samples: Vec<_> = data
        .rsplit(|b| *b == b'\n')
        .filter_map(|line| {
            let row: serde_json::Value = serde_json::from_slice(line).ok()?;
            if row["delivery"] != "sent" {
                return None;
            }
            let ms = &row["latency_ms"];
            Some([
                ms["total"].as_u64()?,
                ms["capture"].as_u64()?,
                ms["queue"].as_u64()?,
                ms["recognition"].as_u64()?,
                ms["cleanup"].as_u64()?,
                row["paste_ms"].as_u64()?,
            ])
        })
        .take(100)
        .collect();
    if samples.is_empty() {
        return "No timed pastes yet.\n".into();
    }
    let mut out = format!(
        "Stop to paste shortcut, last {} successful sends (ms)\n",
        samples.len()
    );
    writeln!(out, "{:<14} {:>8} {:>8}", "Stage", "Median", "P90").unwrap();
    for (i, name) in stages.iter().enumerate() {
        let mut values: Vec<_> = samples.iter().map(|sample| sample[i]).collect();
        values.sort_unstable();
        let mid = values.len() / 2;
        let median = values[mid].midpoint(values[(values.len() - 1) / 2]);
        let p90 = values[(values.len() * 9).div_ceil(10) - 1];
        writeln!(out, "{name:<14} {median:>8} {p90:>8}").unwrap();
    }
    out
}

#[test]
fn only_recent_complete_sent_rows_contribute_and_no_text_is_printed() {
    let mut data = String::from("{\"paste_ms\":15}\n");
    assert_eq!(summarize(data.as_bytes()), "No timed pastes yet.\n");
    for i in 0..=100 {
        let mut row = serde_json::json!({"text":"private", "delivery":"sent", "paste_ms":2,
            "latency_ms":{"total":i*10,"capture":1,"queue":0,"recognition":2,"cleanup":1}});
        writeln!(data, "{row}").unwrap();
        row["delivery"] = "clipboard".into();
        writeln!(data, "{row}").unwrap();
    }
    data.push_str("broken");
    let report = summarize(data.as_bytes());
    assert!(report.contains("100 successful"));
    assert!(
        report
            .split_whitespace()
            .collect::<Vec<_>>()
            .windows(3)
            .any(|v| v == ["total", "505", "900"])
    );
    assert!(!report.contains("private"));
}
