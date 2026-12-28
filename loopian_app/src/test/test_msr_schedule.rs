#![cfg(test)]
//! 小節番号を付けたデータ（`!msr(M)` と `@msr(M)=`）
use super::player::*;

/// 読み込んで、cmds を入力し、end 小節目の頭まで鳴らす
fn play_file(content: &str, cmds: &[&str], end: i32) -> Player {
    let mut p = Player::new();
    p.load(content);
    p.puts(cmds);
    p.run_to(end, 0);
    p
}
fn msrs(content: &str, cmds: &[&str], from: i32, to: i32) -> String {
    play_file(content, cmds, to).msrs(from, to)
}

/// 1 小節ずつのフレーズ・2 小節のフレーズ・弱起・何もない小節
const TUNE: &str = "\
clear
set.bpm(100)
[d,d,d,d]

!msr(2)
[r,r,r,r]
!msr(3)
[m,m,m,m/f,f,f,f]
!msr(6)
[A4:t/s,s,s,s]
!msr(7)
[l,l,l,l//]
!msr(9)
[d,r,m,f]
";
const TUNE_MSRS: &str = "dddd/rrrr/mmmm/ffff/mmmmt/ssss/llll//drmf/drmf";

#[test]
fn one_msr_blocks() {
    // ①: 前のフレーズを最後まで鳴らし、M 小節目の頭から
    let mut p = play_file(TUNE, &["!t", "play"], 11);
    assert_eq!(p.msrs(1, 11), TUNE_MSRS);
    p.assert_all_off_before(10);
    // stop しても予定は残り、もう一度 play すると同じように鳴る
    p.put("stop");
    p.idle(300);
    let first = p.sounds();
    p.restart("play");
    p.run_to(11, 0);
    p.put("stop");
    p.idle(300);
    assert_eq!(p.msrs(1, 11), TUNE_MSRS);
    assert_same_sounds(&first, &p.sounds(), 4);
}
#[test]
fn at_msr_is_same() {
    // 同じ曲を `@msr` で書いても、同じように鳴る
    let mut p = Player::new();
    p.puts(&[
        "set.bpm(100)",
        "[d,d,d,d]",
        "@msr(9)=[d,r,m,f]", // 順番によらない
        "@msr(2)=[r,r,r,r]",
        "@msr(3)=[m,m,m,m/]+",
        "[f,f,f,f]",
        "@msr(6)=[A4:t/s,s,s,s]",
        "@msr(7)=[l,l,l,l//]",
        "play",
    ]);
    p.run_to(11, 0);
    assert_eq!(p.msrs(1, 11), TUNE_MSRS);
    let q = play_file(TUNE, &["!t", "play"], 11);
    assert_same_sounds(&p.sounds(), &q.sounds(), 4);
}
#[test]
fn at_msr_in_block_and_replaced() {
    // ②: `!msr(M)` の下の `@msr(M)=` も鳴る
    let tune = "[d]\n!msr(2)\n@msr(2)=[r]\n@msr(3)=[m]\n";
    assert_eq!(msrs(tune, &["!t", "play"], 1, 5), "d/r/m/m");
    // ⑦: 入れ直すと、新しいほうになる。M−1 小節目の間でも
    let mut p = Player::new();
    p.puts(&["[d]", "@msr(2)=[f]", "@msr(2)=[r]", "@msr(4)=[s]", "play"]);
    p.run_to(3, 1000);
    p.put("@msr(4)=[l]");
    p.run_to(4, 1000);
    p.put("@msr(5)=[t]");
    p.put("@msr(4)=[m]"); // もう始まっている小節には、次の再生から効く
    p.run_to(7, 0);
    assert_eq!(p.msrs(1, 7), "d/r/r/l/t/t");
    p.put("stop");
    p.idle(300);
    p.restart("play");
    p.run_to(6, 0);
    assert_eq!(p.msrs(1, 6), "d/r/r/m/t");
}
#[test]
fn resume_from_msr() {
    // ③: M 小節目から始まり、M 小節目以降は最初から鳴らしたときと同じ
    let all: Vec<&str> = TUNE_MSRS.split('/').collect();
    for m in 1..=9 {
        let cmd = format!("!msr({m})");
        let mut p = play_file(TUNE, &[&cmd, "resume"], 11);
        // 前の小節には、弱起しか鳴らない
        assert_eq!(p.msrs(m - 1, m), if m == 6 { "t" } else { "" }, "{m}");
        assert_eq!(p.msrs(m, 11), all[m as usize - 1..].join("/"), "{m}");
        // 再生中の `!msr` と、set.msr も同じ
        for cmd in [cmd, format!("set.msr({m})")] {
            p.put(&cmd);
            p.restart("resume");
            p.run_to(11, 0);
            assert_eq!(p.msrs(m, 11), all[m as usize - 1..].join("/"), "{cmd}");
        }
    }
    // 予定がなくても、M 小節目から
    let mut p = Player::new();
    p.puts(&["[d,r]", "set.msr(5)", "resume"]);
    p.run_to(7, 0);
    assert_eq!(p.msrs(4, 7), "/dr/dr");
}
#[test]
fn resume_with_head_phrase() {
    // 最初の `!msr` より前のフレーズは、1 小節目から鳴っていたものとして続く
    let tune = "[d,d,d,d/r,r,r,r/m,m,m,m]\nL1.[s//]\n!msr(9)\n[f]\n";
    assert_eq!(
        msrs(tune, &["!msr(5)", "resume"], 5, 10),
        "rrrr/mmmm/dddd/rrrr/f"
    );
}
#[test]
fn resume_after_stop() {
    // 止めた小節から始まる
    let mut p = play_file(TUNE, &["!t", "play"], 6);
    p.put("stop");
    p.idle(300);
    p.restart("resume");
    p.run_to(10, 0);
    assert_eq!(p.msrs(5, 10), "t/ssss/llll//drmf");
}
#[test]
fn file_from_msr_1() {
    // ④: `!msr(1)` から始まるファイル
    let tune = "!msr(1)\n[d]\n!msr(2)\n[r]\n";
    assert_eq!(msrs(tune, &["!t", "play"], 1, 4), "d/r/r");
}
#[test]
fn meter_in_block() {
    // ⑤: ブロックの拍子で読み、M 小節目の頭から変わる
    let tune = "[d,d,d,d]\n!msr(2)\nset.meter(3/4)\n[s,l,t]\n!msr(4)\nset.meter(4/4)\n[d,r,m,f]\n";
    let want: Vec<i32> = [
        [0, 480, 960, 1440].as_slice(),
        &[1920, 2400, 2880, 3360, 3840, 4320],
        &[4800, 5280, 5760, 6240, 6720],
    ]
    .concat();
    let ons =
        |p: &Player| -> Vec<i32> { p.sounds().iter().map(|s| (s.on + 5) / 10 * 10).collect() };
    let p = play_file(tune, &["!t", "play"], 5);
    assert_eq!(ons(&p)[..want.len() - 1], want[..want.len() - 1]);
    // 途中から始めても、4 小節目は 4/4
    let p = play_file(tune, &["!msr(4)", "resume"], 6);
    let ons = ons(&p);
    let rel: Vec<i32> = ons.iter().take(8).map(|t| t - ons[0]).collect();
    assert_eq!(rel, [0, 480, 960, 1440, 1920, 2400, 2880, 3360]);
}
#[test]
fn parts_in_block() {
    // ⑥: パートの切り替えは、書いた順に効く
    let tune = "\
R1
[d]
!msr(2)
[r]
V1
[m]
left1
[f]
R2.[s]
[l]
!msr(3)
[t]
";
    let p = play_file(tune, &["!t", "play"], 4);
    let chs = |m: i32| -> Vec<(char, u8)> {
        let mut v: Vec<(char, u8)> = p
            .ons()
            .iter()
            .zip(p.sounds())
            .filter(|(o, _)| o.0 == m)
            .map(|(o, s)| (o.2, s.ch))
            .collect();
        v.sort();
        v
    };
    // L1 の [f] は、同じブロックの [l] で置き換わる。3 小節目の [t] も L1
    let (r1, v1) = (chs(1)[0].1, chs(2)[1].1);
    assert_ne!(r1, v1);
    assert_eq!(chs(2), [('l', r1), ('m', v1), ('r', r1), ('s', r1)]);
    assert_eq!(chs(3), [('m', v1), ('r', r1), ('s', r1), ('t', r1)]);
}
#[test]
fn fast_and_late() {
    // 速いテンポ・短い拍子でも間に合う
    let tune = |head: &str| {
        let mut s = format!("{head}\n[d]\n");
        for (i, n) in ["r", "m", "f", "s", "l", "t"].iter().enumerate() {
            s += &format!("!msr({})\n[{n}]\n", i + 2);
        }
        s
    };
    let p = play_file(&tune("set.bpm(300)"), &["!t", "play"], 8);
    assert_eq!(p.msrs(1, 8), "d/r/m/f/s/l/t");
    let p = play_file(&tune("set.bpm(300)\nset.meter(3/8)"), &["!t", "play"], 8);
    let ons: Vec<char> = p.ons().iter().map(|o| o.2).collect();
    assert_eq!(ons[..7], ['d', 'r', 'm', 'f', 's', 'l', 't']);
    // 遅れて送ると、M 小節目の途中から、正しい位置で鳴る
    let mut p = Player::new();
    p.puts(&["[d,d,d,d]", "@msr(3)=[r,m,f,s]", "play"]);
    p.run_to(1, 500);
    p.set_stalled(true);
    p.run_to(3, 700);
    p.set_stalled(false);
    p.run_to(5, 0);
    assert_eq!(p.msrs(1, 5), "dddd/dddd/ddfs/rmfs");
    p.assert_all_off_before(4);
}
#[test]
fn composition_in_block() {
    // composition も M 小節目の頭から。`{X@n}` の variation も M 小節目に鳴る
    let tune = "\
{I/I/I/I}
[d,m,s,d]
@1=[t,t,t,t]
!msr(3)
{V/I@1}
!msr(6)
{I}
[]
!msr(7)
[f]
";
    let p = play_file(tune, &["!t", "play"], 8);
    let m: Vec<String> = p.msrs(1, 8).split('/').map(|s| s.to_string()).collect();
    assert_eq!(m[0], m[1]);
    assert_ne!(m[1], m[2], "{m:?}"); // 3 小節目から V
    assert_eq!(m[2], m[4], "{m:?}"); // V に戻る
    assert_ne!(m[3], m[1], "{m:?}"); // variation
    assert_eq!(m[5], "", "{m:?}");
    let vari_first = "{I}\n[d,m,s,d]\n@1=[d,d,d,d]\n!msr(3)\n{I@1/I}\n";
    let p = play_file(vari_first, &["!t", "play"], 6);
    assert_eq!(p.msrs(1, 6), "dmsd/dmsd/dddd/dmsd/dddd");
    // 途中から始めても、和音と variation の位置は同じ
    let p = play_file(vari_first, &["!msr(4)", "resume"], 6);
    assert_eq!(p.msrs(4, 6), "dmsd/dddd");
}
#[test]
fn hand_input_with_schedule() {
    // 手で入力したフレーズは、予定で上書きしたあと、もう一度 play すると戻る
    let mut p = Player::new();
    p.puts(&["[d]", "@msr(3)=[r]", "play"]);
    p.run_to(3, 100);
    p.put("[m]");
    p.run_to(5, 0);
    assert_eq!(p.msrs(1, 5), "d/d/r/m");
    p.put("stop");
    p.idle(300);
    p.restart("play");
    p.run_to(5, 0);
    assert_eq!(p.msrs(1, 5), "m/m/r/r");
    // clear で予定も消える
    p.puts(&["clear", "[s]"]);
    p.restart("play");
    p.run_to(5, 0);
    assert_eq!(p.msrs(1, 5), "s/s/s/s");
}
#[test]
fn rest_of_block() {
    // フレーズ以外の行も、M 小節目に効く。オクターブは、書いた順にフレーズの読み方へ効く
    let tune = "[d]\n!msr(2)\nset.key(D)\nset.oct(5)\n[d]\n!msr(3)\nclear.R1\n!msr(4)\n[d]\n";
    let mut p = play_file(tune, &["!t", "play"], 5);
    assert_eq!(p.msrs(1, 5), "d/r//r");
    p.put("stop");
    p.idle(300);
    let s = p.sounds();
    assert!(s[1].note > s[0].note + 2, "{s:?}");
    // もう一度 play すると、key も oct も戻る
    p.restart("play");
    p.run_to(5, 0);
    p.put("stop");
    p.idle(300);
    assert_same_sounds(&s, &p.sounds(), 4);
    // rit. は、途中から始めた小節でも効く
    let tune = "[d,d,d,d]\n!msr(2)\nrit.fine\n";
    for cmds in [["!t", "play"], ["!msr(2)", "resume"]] {
        let mut p = Player::new();
        p.load(tune);
        p.puts(&cmds);
        p.idle(20_000);
        assert_eq!(p.msrs(2, 4), "dddd/", "{cmds:?}");
        p.assert_all_off();
    }
}
#[test]
fn no_loop_blocks() {
    // 1 回限りのフレーズを続けても、途切れない。nobar() のフレーズも、M 小節目の頭で切り替わる
    let tune =
        "[d,d,d,d//]\n!msr(2)\n[r,r,r,r//]\n!msr(3)\n[m,m,m].nobar()\n!msr(5)\n[f,f,f,f//]\n";
    assert_eq!(
        msrs(tune, &["!t", "play"], 1, 7),
        "dddd/rrrr/mmmm/mmmm/ffff/"
    );
}
#[test]
fn converted_to_timeline() {
    // `!cnv2tl` で `!msr` に変換しても、同じように鳴る
    let tune = "\
set.bpm(100)
L1
@msr(1)=[d,m,s,m/d,f,l,f]
@msr(3)=[t,r,s,r//]
R1
@msr(1)=[hs,m//]
@msr(2)=[A4:e'd,r/m,r,d,r]
@msr(5)=[d]
";
    let converted = crate::file::cnv_file::convert_text(tune);
    assert!(converted.contains("!msr(3)\nL1.[t,r,s,r//]"), "{converted}");
    let p = play_file(tune, &["!t", "play"], 7);
    let q = play_file(&converted, &["!t", "play"], 7);
    assert!(p.sounds().len() > 20);
    assert_same_sounds(&p.sounds(), &q.sounds(), 4);
}
#[test]
fn pedal_in_block() {
    // ペダルも M 小節目の頭から替わる（1 小節の中の踏み離しの数で見分ける）
    let tune = "[d]\nD.[*_/*_*_/*_*_*_/*_]\n!msr(3)\nD.[*_*_/*_]\n!msr(6)\nD.[]\n";
    let p = play_file(tune, &["!t", "play"], 8);
    assert_eq!(p.dampers(1, 8), [2, 4, 4, 2, 4, 0, 0]);
    let p = play_file(tune, &["!msr(4)", "resume"], 8);
    assert_eq!(p.dampers(4, 8), [2, 4, 0, 0]);
}
