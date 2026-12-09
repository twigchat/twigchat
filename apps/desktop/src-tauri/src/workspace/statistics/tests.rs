use std::fs;

use super::*;

#[test]
fn report_uses_local_calendar_days_and_existing_emote_rankings() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::new(directory.path().into());
    let today = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    fs::write(
        directory.path().join("emote-usage.json"),
        br#"{"Pond":3,"pond":1,"A":2,"B":2,"C":2,"D":2,"Zero":0}"#,
    )
    .unwrap();
    for offset in [0, 0, 1, 6, 7] {
        workspace
            .record_message_sent(today - Days::new(offset))
            .unwrap();
    }
    let leap_day = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
    workspace.record_message_sent(leap_day).unwrap();
    workspace.record_message_sent(today + Days::new(1)).unwrap();
    let report = workspace.chat_statistics(today).unwrap();
    let days: Vec<_> = report
        .days
        .iter()
        .map(|day| (day.date.to_string(), day.count))
        .collect();
    assert_eq!(days.len(), 7);
    assert_eq!(days[0], ("2026-01-01".into(), 2));
    assert_eq!(days[1], ("2025-12-31".into(), 1));
    assert_eq!(days[2], ("2025-12-30".into(), 0));
    assert_eq!(days[6], ("2025-12-26".into(), 1));
    assert_eq!(report.messages_by_day.len(), 5);
    assert_eq!(report.messages_by_day[&leap_day], 1);
    assert_eq!(report.messages_by_day[&today], 2);
    assert!(!report.messages_by_day.contains_key(&(today + Days::new(1))));
    let favorites: Vec<_> = report
        .favorite_emotes
        .iter()
        .map(|emote| (emote.name.as_str(), emote.count))
        .collect();
    assert_eq!(
        favorites,
        [("Pond", 3), ("A", 2), ("B", 2), ("C", 2), ("D", 2)]
    );
}

#[test]
fn overlapping_confirmations_from_different_rooms_increment_the_same_day() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::new(directory.path().into());
    let day = NaiveDate::from_ymd_opt(2026, 11, 29).unwrap();
    std::thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| workspace.record_message_sent(day).unwrap());
        }
    });
    assert_eq!(workspace.chat_statistics(day).unwrap().days[0].count, 8);
}
