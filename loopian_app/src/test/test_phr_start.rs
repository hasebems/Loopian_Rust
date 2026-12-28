#![cfg(test)]
//! フレーズの始まり方（`[..]` と `[..]>`）
use super::player::*;

const LOOP1: &str = "[d,r,m,f]";
const LOOP2: &str = "[d,r,m,f/s,l,t,d]";

/// setup → play → at で入力 → 終わりの小節まで
fn run(setup: &[&str], at: (i32, i32), input: &str, end: i32) -> Player {
    let mut p = Player::new();
    p.puts(setup);
    p.put("play");
    p.run_to(at.0, at.1);
    p.put(input);
    p.run_to(end, 0);
    p
}

#[test]
fn normal_waits_for_loop_end() {
    // 今の周を最後まで鳴らしてから、頭から。長さ・送る時点によらない
    for at in [(1, 10), (1, 1000), (2, 10), (2, 1000), (2, 1700)] {
        for (input, msrs) in [
            ("[m,m,m,m]", "mmmm/mmmm/mmmm"),
            ("[m,m,m,m/r,r,r,r]", "mmmm/rrrr/mmmm"),
            ("[m,m,m,m/r,r,r,r/d,d,d,d]", "mmmm/rrrr/dddd"),
        ] {
            let p = run(&[LOOP2], at, input, 6);
            assert_eq!(
                p.msrs(1, 6),
                format!("drmf/sltd/{msrs}"),
                "{at:?} {input}"
            );
        }
    }
}
#[test]
fn normal_after_no_loop_and_silence() {
    // `//` のフレーズの途中・終わったあと、何も鳴っていないとき
    let p = run(&["[d,r,m,f//]"], (1, 1000), "[m,m,m,m]", 4);
    assert_eq!(p.msrs(1, 4), "drmf/mmmm/mmmm");
    let p = run(&["[d,r,m,f//]"], (3, 1000), "[m,m,m,m//]", 6);
    assert_eq!(p.msrs(1, 6), "drmf///mmmm/");
    let p = run(&["L1.[d,d,d,d]"], (2, 1000), "[m]", 4);
    assert_eq!(p.msrs(2, 4), "dddd/mdddd");
}
#[test]
fn normal_with_nobar() {
    // 新しいフレーズが nobar() なら、鳴り終わった直後から
    let p = run(&["[d,r,m].nobar()"], (1, 100), "[s,l,t,d,r].nobar()", 3);
    assert_eq!(p.msrs(1, 3), "drms/ltdr");
    // nobar() でなければ、鳴り終わったあとの小節頭から
    let p = run(&["[d,r,m].nobar()"], (1, 100), "[s,l,t,d]", 3);
    assert_eq!(p.msrs(1, 3), "drm/sltd");
}
#[test]
fn normal_with_auftakt() {
    // 弱起の部分は、切り替わる時点より前に鳴る
    let p = run(&[LOOP2], (1, 100), "[A4:f/m,m,m,m]", 4);
    assert_eq!(p.msrs(1, 3), "drmf/sltdf");
    assert_eq!(p.ons()[8..10], [(2, 1440, 'f'), (3, 0, 'm')]);
    // 間に合わなかった弱起の音は鳴らない
    let p = run(&[LOOP2], (2, 1000), "[A2:r,m,f/m,m,m,m]", 4);
    assert_eq!(p.ons()[4..10].iter().filter(|o| o.2 == 'f').count(), 1);
    assert!(!p.ons()[4..].iter().any(|o| o.0 == 2 && o.2 == 'r'));
    assert_eq!(p.msrs(3, 4).matches('m').count(), 5);
}
#[test]
fn chase_same_length() {
    // 同じ長さなら、いつでもすぐ差し替わる
    let new = "[m,m,m,m/r,r,r,r]>";
    let p = run(&[LOOP2], (1, 500), new, 5);
    assert_eq!(p.msrs(1, 5), "drmm/rrrr/mmmm/rrrr");
    let p = run(&[LOOP2], (2, 500), new, 5);
    assert_eq!(p.msrs(1, 5), "drmf/slrr/mmmm/rrrr");
    let p = run(&[LOOP1], (2, 500), "[s,s,s,s]>", 4);
    assert_eq!(p.msrs(1, 4), "drmf/drss/ssss");
}
#[test]
fn chase_longer() {
    let new = "[d,d,d,d/r,r,r,r/m,m,m,m]>";
    // 最後の小節より前なら、続きへ進む
    let p = run(&[LOOP2], (1, 500), new, 5);
    assert_eq!(p.msrs(1, 5), "drdd/rrrr/mmmm/dddd");
    // 最後の小節なら追いかけず、次の小節から、頭から
    let p = run(&[LOOP2], (2, 500), new, 6);
    assert_eq!(p.msrs(1, 6), "drmf/sltd/dddd/rrrr/mmmm");
    let p = run(&[LOOP1], (1, 500), new, 5);
    assert_eq!(p.msrs(1, 5), "drmf/dddd/rrrr/mmmm");
}
#[test]
fn chase_shorter_and_late() {
    let p = run(&[LOOP2], (1, 500), "[m,m,m,m]>", 4);
    assert_eq!(p.msrs(1, 4), "drmf/sltd/mmmm");
    // 次のループを用意したあと
    let p = run(&["[ed,r,m,f,s,l,t,d]"], (1, 1500), "[s,s,s,s]>", 3);
    assert_eq!(p.msrs(1, 3), "drmfsltd/ssss");
}
#[test]
fn variation_plays_to_the_end() {
    let setup = ["@1=[s,l,t,d/t,t,t,t]", LOOP1, "{O/O@1/O/O/O/O}"];
    for (at, input) in [
        ((1, 500), "[m,m,m,m]"),  // variation の直前
        ((2, 500), "[m,m,m,m]"),  // 途中
        ((3, 1700), "[m,m,m,m]"), // 次を用意したあと
        ((2, 500), "[m,m,m,m]>"),
    ] {
        let p = run(&setup, at, input, 6);
        assert_eq!(p.msrs(1, 6), "drmf/sltd/tttt/mmmm/mmmm", "{at:?} {input}");
    }
    // variation のあと、`//` のフレーズは 1 回だけ
    let p = run(&setup, (2, 500), "[m,m,m,m//]", 6);
    assert_eq!(p.msrs(1, 6), "drmf/sltd/tttt/mmmm/");
}
#[test]
fn resend_keeps_start() {
    // 待っているフレーズを oct・bpm で作り直しても、始まる時点は変わらない
    let mut p = run(&[LOOP2], (1, 100), "[m,m,m,m/r,r,r,r]", 1);
    p.puts(&["set.bpm(120)", "set.oct(+1)"]);
    p.run_to(4, 0);
    assert_eq!(p.msrs(1, 4), "drmf/sltd/mmmm");
    assert_eq!(p.sounds()[8].note, 76);
    // 鳴っているフレーズは、すぐ変わる
    let p = run(&[LOOP2], (1, 500), "set.oct(+1)", 2);
    let notes: Vec<u8> = p.sounds()[..4].iter().map(|s| s.note).collect();
    assert_eq!(notes, [60, 62, 76, 77]);
}
#[test]
fn chase_mark_syntax() {
    let mut p = Player::new();
    for ok in [
        "[d,r]>",
        "[d,r]>.dyn(p)",
        "R1.[d,r]>.rpt(1)",
        "[>d,r]",
        "[<d,r>!]",
        "V1.[d]>",
    ] {
        assert!(p.put(ok).starts_with("Set Phrase!"), "{ok}");
    }
    for ng in [
        "[d,r].dyn(p)>",
        "[d,r]+>",
        "[d,r]>+",
        "[d,r]>>",
        "@1=[d,r]>",
        "@msr(2)=[d]>",
        "D.[o]>",
    ] {
        let ans = p.put(ng);
        assert!(ans.starts_with("'>'"), "{ng}: {ans}");
    }
    // `]+` でつなぐときは、最後の行に書く
    p.put("[d,r,m,f/]+");
    assert!(p.put("[s]>").starts_with("Set Phrase!"));
    // 付けられない宛先なら、保留は残る
    p.put("@1=[d,r,m,f/]+");
    assert!(p.put("[s]>").starts_with("'>'"));
    assert!(p.put("[s]").starts_with("Set Variation"));
}
