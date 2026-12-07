#![cfg(test)]
use crate::common::lpnlib::Meter;
use crate::elapse::meter_map::{AbsTick, MeterMap};

fn t(tick: i32) -> AbsTick {
    AbsTick::new(tick)
}

#[test]
fn single_meter() {
    let mm = MeterMap::new(Meter(4, 4));
    assert_eq!(mm.to_msr_tick(t(0)), (0, 0));
    assert_eq!(mm.to_msr_tick(t(1919)), (0, 1919));
    assert_eq!(mm.to_msr_tick(t(1920 * 3 + 100)), (3, 100));
    assert_eq!(mm.msr_top(3), t(1920 * 3));
    // 小節頭ちょうどなら、その次の小節頭
    assert_eq!(mm.next_msr_top(t(0)), t(1920));
    assert_eq!(mm.next_msr_top(t(1919)), t(1920));
    assert_eq!(mm.next_beat_top(t(0)), t(480));
    assert_eq!(mm.next_beat_top(t(1500)), t(1920));
    assert_eq!(mm.msr_top(1), t(1920));
}

#[test]
fn eighth_note_meter() {
    let mm = MeterMap::new(Meter(5, 8));
    assert_eq!(mm.msr_top(1), t(1200));
    assert_eq!(mm.next_beat_top(t(0)), t(240));
    assert_eq!(mm.to_msr_tick(t(1200 * 2 + 250)), (2, 250));
    assert_eq!(mm.next_beat_top(t(1100)), t(1200));
}

#[test]
fn reserve_applies_at_next_msr_top() {
    // 4/4 の 1 小節目の途中で 3/4 を予約する
    let mut mm = MeterMap::new(Meter(4, 4));
    mm.reserve(t(1920 + 700), Meter(3, 4));
    // 2 小節目の頭から 3/4
    assert_eq!(mm.msr_top(2), t(1920 * 2));
    assert!(mm.meter_at(t(1920 * 2 - 1)) == Meter(4, 4));
    assert!(mm.meter_at(t(1920 * 2)) == Meter(3, 4));
    // 2 つ先の小節頭は 1920 + 1440
    assert_eq!(mm.next_msr_top(t(1920 * 2)), t(1920 * 2 + 1440));
    assert_eq!(mm.msr_top(4), t(1920 * 2 + 1440 * 2));
    assert_eq!(mm.to_msr_tick(t(1920 * 2 + 1440 + 10)), (3, 10));
    // 拍子変更の前の区間も変わらない
    assert_eq!(mm.to_msr_tick(t(1920 + 10)), (1, 10));
    assert_eq!(mm.next_beat_top(t(1920 * 2 - 100)), t(1920 * 2));
}

#[test]
fn reserve_at_msr_top_applies_next_msr() {
    // 小節頭ちょうどの予約は、その次の小節頭から
    let mut mm = MeterMap::new(Meter(4, 4));
    mm.reserve(t(1920), Meter(3, 4));
    assert!(mm.meter_at(t(1920)) == Meter(4, 4));
    assert!(mm.meter_at(t(1920 * 2)) == Meter(3, 4));
}

#[test]
fn reserve_overwrites_and_cancels() {
    let mut mm = MeterMap::new(Meter(4, 4));
    // 同じ小節のうちに予約し直すと、後の予約だけが残る
    mm.reserve(t(100), Meter(3, 4));
    mm.reserve(t(200), Meter(6, 8));
    assert!(mm.meter_at(t(1920)) == Meter(6, 8));
    assert_eq!(mm.msr_top(2), t(1920 + 1440));
    // 今の拍子に戻すと、予約は取り消される
    mm.reserve(t(300), Meter(4, 4));
    assert_eq!(mm.msr_top(2), t(1920 * 2));
}

#[test]
fn successive_meter_changes() {
    // 4/4 → (2 小節目から) 3/4 → (4 小節目から) 5/8
    let mut mm = MeterMap::new(Meter(4, 4));
    mm.reserve(t(1920 + 1), Meter(3, 4));
    let m3 = 1920 * 2 + 1440;
    mm.reserve(t(m3 + 1), Meter(5, 8));
    assert_eq!(mm.msr_top(4), t(m3 + 1440));
    assert_eq!(mm.msr_top(6), t(m3 + 1440 + 1200 * 2));
    assert_eq!(mm.to_msr_tick(t(m3 + 1440 + 1200 + 5)), (5, 5));
    assert_eq!(mm.next_msr_top(t(m3 + 1439)), t(m3 + 1440));
    // 前の区間を引いても正しい
    assert_eq!(mm.to_msr_tick(t(1920 * 2 + 5)), (2, 5));
    assert_eq!(mm.msr_top(1), t(1920));
}

#[test]
fn reset_rebuilds_with_one_meter() {
    let mut mm = MeterMap::new(Meter(4, 4));
    mm.reserve(t(100), Meter(3, 4));
    mm.reset(Meter(3, 4));
    assert_eq!(mm.msr_top(5), t(1440 * 5));
    assert_eq!(mm.to_msr_tick(t(1440 * 5 + 3)), (5, 3));
}

#[test]
fn reserve_at_msr() {
    let mut mm = MeterMap::new(Meter(4, 4));
    mm.reserve_at_msr(3, Meter(3, 4));
    assert_eq!(mm.msr_top(3), t(1920 * 3));
    assert_eq!(mm.msr_top(4), t(1920 * 3 + 1440));
    // 小節 0 からの予約は、目盛りの作り直しと同じ
    mm.reserve_at_msr(0, Meter(6, 8));
    assert_eq!(mm.msr_top(2), t(1440 * 2));
    assert!(mm.latest_meter() == Meter(6, 8));
}

#[test]
fn ceil_msr_top() {
    // 4/4 のあと、2 小節目の頭（3840）から 3/4
    let mut mm = MeterMap::new(Meter(4, 4));
    mm.reserve_at_msr(2, Meter(3, 4));
    // 小節頭はそのまま
    assert_eq!(mm.ceil_msr_top(t(0)), t(0));
    assert_eq!(mm.ceil_msr_top(t(3840)), t(3840));
    // 小節の途中は、次の小節頭
    assert_eq!(mm.ceil_msr_top(t(1)), t(1920));
    assert_eq!(mm.ceil_msr_top(t(3000)), t(3840));
    // 拍子が変わったあとは、新しい拍子の小節頭
    assert_eq!(mm.ceil_msr_top(t(3840 + 480)), t(3840 + 1440));
    assert_eq!(mm.ceil_msr_top(t(3840 + 1440)), t(3840 + 1440));
}
