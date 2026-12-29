#![cfg(test)]
//! 小節の途中でのテンポ変化（`set.bpm(B).beat(N)`、`fermata(S)`、`rit.from(N).beat(N)`）
use super::player::Player;

fn play(tune: &str) -> Player {
    let mut p = Player::new();
    p.load(tune);
    p.puts(&["!t", "play"]);
    p
}
/// 1ms の刻みの誤差を許して比べる
fn near(a: i32, b: i32) {
    assert!((a - b).abs() <= 4, "{a} != {b}");
}
/// 2 つの位置の間にかかる時間（ms）
fn span(p: &mut Player, from: (i32, i32), to: (i32, i32)) -> i32 {
    let t = p.reach(from.0, from.1).0;
    p.reach(to.0, to.1).0 - t
}
const HEAD: &str = "set.bpm(120)\n[d,r,m,f]\n";

#[test]
fn bpm_at_beat() {
    // 120 BPM で 1 拍 500ms、60 BPM で 1000ms
    let mut p = play(&format!(
        "{HEAD}!msr(2)\nset.bpm(60).beat(3)\nset.bpm(120).beat(4)\n!msr(3)\nset.bpm(60).beat(2:1/2)\n"
    ));
    near(span(&mut p, (2, 0), (2, 960)), 1000);
    near(span(&mut p, (2, 960), (2, 1440)), 1000);
    near(span(&mut p, (2, 1440), (3, 0)), 500);
    near(span(&mut p, (3, 0), (3, 720)), 750);
    near(span(&mut p, (3, 720), (3, 960)), 500);
    assert_eq!(p.reach(4, 0).1, 60);
}
#[test]
fn bpm_near_msr_end() {
    // 次の小節の頭のテンポが先に届いていても、前の小節の終わりの変化は消えない
    let mut p = play(&format!(
        "{HEAD}!msr(2)\nset.bpm(60).beat(4:3/4)\n!msr(3)\nset.bpm(240)\n"
    ));
    near(span(&mut p, (2, 1440), (2, 1800)), 375);
    near(span(&mut p, (2, 1800), (3, 0)), 250);
    near(span(&mut p, (3, 0), (3, 480)), 250);
}
#[test]
fn bpm_in_new_meter() {
    // 6/8 の 4 拍目は、小節の真ん中。前の小節から拍子が変わっても、変わったあとの拍で数える
    let mut p = play(&format!(
        "{HEAD}!msr(2)\nset.meter(6/8)\nset.bpm(60).beat(4)\n"
    ));
    near(span(&mut p, (2, 0), (2, 720)), 1500);
    near(span(&mut p, (2, 720), (2, 960)), 1000);
}
#[test]
fn fermata_hold() {
    let mut p = play(&format!("{HEAD}!msr(2)\nfermata(1.5).beat(4)\n"));
    near(span(&mut p, (2, 0), (2, 1440)), 1500);
    near(span(&mut p, (2, 1440), (3, 0)), 2000);
    near(span(&mut p, (3, 0), (4, 0)), 2000);
    // 音は飛ばず、弾き直しもしない
    assert_eq!(p.msrs(1, 4), "drmf/drmf/drmf");
}
#[test]
fn sound_is_kept_during_hold() {
    // 16 分音符が、2 秒より長く止めても切れない
    let mut p = play("set.bpm(120)\n[qd,r,m,f,d,r,m,f,d,r,m,f,d,r,m,f]\n!msr(2)\nfermata(4)\n");
    p.reach(2, 0);
    p.idle(3_900);
    let last = p.sounds().last().unwrap().clone();
    assert_eq!((last.on + 5) / 10 * 10, 1920);
    assert_eq!(last.off, i32::MAX, "止めている間に切れた");
    p.reach(4, 0);
    p.assert_all_off_before(4);
}
#[test]
fn resume_is_ignored_during_hold() {
    let mut p = play(&format!("{HEAD}!msr(2)\nfermata(1)\n"));
    let t = p.reach(2, 0).0;
    p.idle(200);
    p.put("resume");
    near(p.reach(2, 480).0 - t, 1500);
    // fermata(S) のない fermata は、今までどおり resume を待つ
    let mut p = play(&format!("{HEAD}!msr(2)\nfermata\n"));
    p.reach(2, 0);
    p.idle(5_000);
    assert_eq!(p.pos(), (2, 0));
    p.put("resume");
    near(span(&mut p, (2, 480), (3, 0)), 1500);
}
#[test]
fn bpm_and_fermata_at_same_beat() {
    // 止まったあと、新しいテンポで続ける（書いた順によらない）
    for lines in [
        "fermata(1).beat(3)\nset.bpm(60).beat(3)",
        "set.bpm(60).beat(3)\nfermata(1).beat(3)",
    ] {
        let mut p = play(&format!("{HEAD}!msr(2)\n{lines}\n"));
        near(span(&mut p, (2, 960), (2, 1440)), 2000);
    }
}
#[test]
fn rit_range() {
    let slow = |p: &mut Player, msr, tick| p.reach(msr, tick).1 < 118;
    for (cmd, before, inside, end) in [
        ("rit.beat(4)", (2, 0), (2, 1300), (2, 1440)),
        ("rit.from(3)", (2, 960), (2, 1800), (3, 0)),
        ("rit.from(2).beat(4)", (2, 480), (2, 1300), (2, 1440)),
        ("rit.from(3).bar(2).beat(4)", (2, 960), (3, 1300), (3, 1440)),
        ("rit.bar(2).beat(1)", (2, 0), (2, 1800), (3, 0)),
        (
            "rit.from(2:1/2).beat(3:1/2)",
            (2, 720),
            (2, 1150),
            (2, 1200),
        ),
    ] {
        let mut p = play(&format!("{HEAD}!msr(2)\n{cmd}\n"));
        if before.1 > 0 {
            assert!(
                !slow(&mut p, before.0, before.1 - 10),
                "{cmd}: 早く始まった"
            );
        }
        assert!(slow(&mut p, inside.0, inside.1), "{cmd}: 遅くなっていない");
        assert_eq!(p.reach(end.0, end.1).1, 120, "{cmd}: 終わっていない");
        near(span(&mut p, (4, 0), (5, 0)), 2000);
        assert_eq!(p.msrs(1, 5), "drmf/drmf/drmf/drmf", "{cmd}");
    }
}
#[test]
fn rit_with_fermata_and_bpm() {
    let mut p = play(&format!(
        "{HEAD}!msr(2)\nrit.from(2).beat(4).fermata(2).bpm(60)\n"
    ));
    near(span(&mut p, (2, 1440), (3, 0)), 3000);
    // 2 か所に分けて書いても、つなげて書いても同じ
    for tune in [
        "!msr(2)\nrit.\n!msr(3)\nfermata(2)\n",
        "!msr(2)\nrit.fermata(2)\n",
    ] {
        let mut p = play(&format!("{HEAD}{tune}"));
        assert!(p.reach(2, 1800).1 < 100);
        near(span(&mut p, (3, 0), (3, 480)), 2500);
        assert_eq!(p.reach(3, 480).1, 120);
    }
}
#[test]
fn events_wait_for_rit_end() {
    let mut p = play(&format!(
        "{HEAD}!msr(2)\nrit.\nset.bpm(60).beat(2)\nfermata(1).beat(3)\n"
    ));
    assert!((61..120).contains(&p.reach(2, 1800).1));
    near(span(&mut p, (3, 0), (3, 480)), 2000);
}
#[test]
fn meter_waits_for_rit_end() {
    // 3 小節目の 3 拍目まで rit.。3 小節目からの 3/4 は、4 小節目の頭からになる
    let mut p = play(&format!(
        "{HEAD}!msr(2)\nrit.bar(2).beat(3)\n!msr(3)\nset.meter(3/4)\n"
    ));
    p.run_to(3, 1800);
    p.run_to(4, 1400);
    p.run_to(5, 0);
}
#[test]
fn bpm_and_rit_at_same_msr() {
    // 新しいテンポにしてから rit. し、新しいテンポに戻る
    let mut p = play(&format!("{HEAD}!msr(2)\nset.bpm(200)\nrit.\n"));
    assert!(p.reach(2, 480).1 > 150);
    assert!(p.reach(2, 1800).1 < 150);
    assert_eq!(p.reach(3, 0).1, 200);
}
#[test]
fn elastic_and_rit_end_in_msr() {
    // 小節の途中で rit. が終わっても、揺れの計算で位置が戻ったり飛んだりしない
    let mut p = play(&format!(
        "{HEAD}set.elasticity(Ballade,10)\n!msr(2)\nrit.beat(2:1/2)\n!msr(3)\nfermata(1).beat(2)\n"
    ));
    let mut last = p.pos();
    p.run_to(2, 0);
    while p.pos().0 < 4 {
        p.idle(1);
        let pos = p.pos();
        assert!(
            pos >= last && (pos.0 > last.0 || pos.1 - last.1 < 6),
            "{last:?} -> {pos:?}"
        );
        last = pos;
    }
}
#[test]
fn typed_by_hand() {
    // 次の小節の拍になる
    let mut p = play(HEAD);
    p.run_to(2, 100);
    p.put("set.bpm(60).beat(3)");
    assert_eq!(p.reach(2, 1900).1, 120);
    assert_eq!(p.reach(3, 940).1, 120);
    assert_eq!(p.reach(3, 965).1, 60);
    p.put("rit.beat(3)");
    assert_eq!(p.reach(3, 1900).1, 60);
    assert!(p.reach(4, 900).1 < 50);
    p.put("fermata(1)");
    near(span(&mut p, (5, 0), (5, 480)), 2000);
}
#[test]
fn start_from_msr() {
    let tune = format!(
        "{HEAD}!msr(2)\nset.bpm(60).beat(4)\nset.bpm(90).beat(2)\nfermata(3).beat(3)\n!msr(4)\nset.bpm(200).beat(2)\n"
    );
    for m in [3, 4] {
        let mut p = Player::new();
        p.load(&tune);
        p.puts(&[&format!("!msr({m})"), "resume"]);
        assert_eq!(p.reach(m, 10).1, 60); // 書いた順ではなく、最後の拍のもの
        near(span(&mut p, (4, 100), (4, 400)), 625);
        assert_eq!(p.reach(4, 500).1, 200);
    }
    // 始まる小節のものは、その位置で効く
    let mut p = Player::new();
    p.load(&tune);
    p.puts(&["!msr(2)", "resume"]);
    assert_eq!(p.reach(2, 100).1, 120);
    near(span(&mut p, (2, 960), (2, 1440)), 3667);
}
#[test]
fn replay_and_stop() {
    // 止めると予約は消え、再生し直すと同じように鳴る
    let mut p = play(&format!("{HEAD}!msr(2)\nfermata(2).beat(3)\n"));
    p.run_to(2, 960);
    p.idle(500);
    p.put("stop");
    p.idle(50);
    p.assert_all_off();
    p.restart("play");
    near(span(&mut p, (1, 0), (2, 0)), 2000);
    near(span(&mut p, (2, 960), (3, 0)), 3000);
}
#[test]
fn wrong_input() {
    let mut p = play(HEAD);
    p.run_to(1, 100);
    for (cmd, msg) in [
        ("set.bpm(60).beat(5)", "Number is wrong."),
        ("set.bpm(60).beat(0)", "Number is wrong."),
        ("set.bpm(60).beat(2.5)", "Number is wrong."),
        ("set.bpm(60).beat(2:2/2)", "Number is wrong."),
        ("set.bpm(60).beat(2:1/0)", "Number is wrong."),
        ("set.bpm(60).from(2)", "what?"),
        ("fermata(0)", "Number is wrong."),
        ("fermata(x)", "Number is wrong."),
        ("fermata.beat(3)", "This combination can't be used!"),
        ("rit.beat(3).fermata", "This combination can't be used!"),
        ("rit.fine.beat(3)", "This combination can't be used!"),
        ("rit.from(3).beat(2)", "Number is wrong."),
    ] {
        assert!(p.put(cmd).contains(msg), "{cmd}: {}", p.put(cmd));
    }
    p.run_to(2, 1900);
    assert_eq!(p.reach(3, 0).1, 120);
    p.put("stop");
    p.idle(50);
    assert!(p.put("set.bpm(60).beat(3)").contains("Not playing"));
}
