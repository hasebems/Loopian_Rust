#![cfg(test)]
//! 小節冒頭のタイ
use super::player::*;
use crate::cmd::seq_stock::{DataStock, InputMeter, PhraseDataStock};
use crate::cmd::txt2seq_phr::{RecombinedPhr, complement_phrase, recombine_to_internal_format};
use crate::common::lpnlib::*;

fn read(txt: &str) -> RecombinedPhr {
    let split: Vec<String> = match txt.split_once("].") {
        Some((a, b)) => vec![format!("{a}]"), b.to_string()],
        None => vec![txt.to_string()],
    };
    recombine_to_internal_format(
        &complement_phrase(split, "dms"),
        InputMode::Closer,
        60,
        1920,
    )
}
/// (tick, 階名, 音価) を並べる
fn notes(txt: &str) -> Vec<(i16, u8, i16)> {
    let mut out = Vec::new();
    let pc = |n: &NoteNum| match n {
        NoteNum::Num(n) => n % 12,
        _ => panic!(),
    };
    for e in read(txt).evts.iter() {
        match e {
            PhrEvt::Note(e) => out.push((e.tick, pc(&e.note), e.dur)),
            PhrEvt::NoteList(e) => {
                for (n, l) in e.notes.iter().zip(e.lens.iter()) {
                    out.push((e.tick, pc(n), l.dur));
                }
            }
            _ => (),
        }
    }
    out
}
fn head(txt: &str) -> Vec<(i32, i16, Vec<u8>)> {
    read(txt)
        .head_ties
        .into_iter()
        .map(|t| (t.dur, t.artic, t.notes))
        .collect()
}

#[test]
fn length_of_tie() {
    // (タイ, 伸びる長さ, 次の音の音価)
    for (tie, dur, next) in [
        ("_h", 960, 960),
        ("_h'", 1440, 1440),
        ("_h_e", 1200, 240),
        ("_e_h", 1200, 960),
        ("_", 480, 480),
        (".", 480, 480),
        ("..", 960, 480),
        ("_q", 480, 480),
        ("_3q", 320, 320),
        ("_w(100)", 100, 100),
    ] {
        let evts = notes(&format!("[d,r,m,qf/{tie},s]"));
        assert_eq!(evts[3], (1440, 5, 480 + dur), "{tie}");
        // 小節線を超える分は切る
        let next = next.min(1920 - dur);
        assert_eq!(evts[4], (1920 + dur, 7, next), "{tie}");
    }
    for tie in ["_o", "o", "_h_h"] {
        assert_eq!(notes(&format!("[d,r,m,qf/{tie}/qs]"))[3].2, 2400, "{tie}");
    }
    // `_o` のあとも、基準音価は変わらない
    assert_eq!(notes("[hd,r/_o/s]")[2], (3840, 7, 960));
}
#[test]
fn dot_after_tie() {
    let r = read("[d,r,m,f/_h.,s]");
    assert!(r.tie_dot);
    assert_eq!(notes("[d,r,m,f/_h.,s]"), notes("[d,r,m,f/_h,s]"));
    assert!(!read("[d,r,m,f/..,s]").tie_dot);
    assert!(!read("[d,r,m,f/_h_h]").tie_dot);
    let mut p = Player::new();
    for cmd in ["[d,r,m,f/_h.,s]", "@msr(3)=[_h.,s]", "@1=[_h.,s]"] {
        let ans = p.put(cmd);
        assert!(ans.contains("'.' after a tie is ignored"), "{cmd}: {ans}");
    }
}
#[test]
fn part_of_chord() {
    assert_eq!(
        notes("[hd,dms/_qm,r]"),
        [
            (0, 0, 960),
            (960, 0, 960),
            (960, 4, 1440),
            (960, 7, 960),
            (2400, 2, 480)
        ]
    );
    // 残っている音の中から選ぶ
    let durs = |t: &str| notes(t).iter().take(3).map(|n| n.2).collect::<Vec<_>>();
    assert_eq!(durs("[dmso/_mo/_q]"), [1920, 4320, 1920]);
    assert_eq!(durs("[dmso/_mo/_qd]"), [1920, 3840, 1920]);
    // 当てはまる音がない
    assert_eq!(durs("[dmso/_qf]"), [1920, 1920, 1920]);
    // 複数の音、オクターブ、書く順
    assert_eq!(durs("[dmso/_hds]"), [2880, 1920, 2880]);
    assert_eq!(durs("[dmso/_h+d-s]"), [2880, 1920, 2880]);
    assert_eq!(durs("[dmso/_hm_e]"), [1920, 3120, 1920]);
    assert_eq!(durs("[dm+do/_hd]"), [2880, 1920, 2880]);
    // mv() で動かした音も、書いた階名で選ぶ
    assert_eq!(durs("[dmso/_hm].mv(2)"), [1920, 2880, 1920]);
    // 単音
    assert_eq!(notes("[do/_hd]"), [(0, 0, 2880)]);
    assert_eq!(notes("[do/_hr]"), [(0, 0, 1920)]);
    // 次の音の高さは、タイに書いた階名によらない
    assert_eq!(notes("[dmso/_qs,r]")[3], (2400, 2, 480));
}
#[test]
fn artic_of_tie() {
    // 書いたものが全体の長さにかかる。伸ばさない音には、かからない
    let r = read("[dmso/_qm!]");
    let PhrEvt::NoteList(e) = &r.evts[0] else {
        panic!()
    };
    let artic: Vec<i16> = e.lens.iter().map(|l| l.artic).collect();
    assert_eq!(artic, [100, 50, 100]);
}
#[test]
fn tie_needs_sound_up_to_barline() {
    assert_eq!(notes("[d,x,x,x/_q]"), [(0, 0, 480)]);
    assert_eq!(notes("[d,r//]")[1].2, 480);
}
#[test]
fn head_tie() {
    let all = |d: i32| (d, 100, Vec::new());
    assert_eq!(head("[_q,s,l,t]"), [all(480)]);
    assert_eq!(notes("[_q,s,l,t]")[0], (480, 7, 480));
    assert_eq!(head("[.,s,l,t]"), [all(480)]);
    assert_eq!(head("[o]"), [all(1920)]);
    assert_eq!(head("[_h~,s]"), [(960, 120, Vec::new())]);
    assert_eq!(head("[_hds,s]"), [(960, 100, vec![0, 7])]);
    // 続く小節の冒頭
    assert_eq!(head("[o/_h,s]"), [all(1920), all(960)]);
    assert_eq!(head("[_q,x/_h,s]"), [all(480)]);
    // はみ出し・休符・弱起
    assert_eq!(head("[_h_h_h]"), [all(1920)]);
    assert!(read("[_h_h_h]").overflow);
    assert!(head("[x,s]").is_empty());
    assert!(head("[d,_q,s]").is_empty());
    assert!(head("[A3:s,l/d]").is_empty());
    // 送るデータに載り、[] で消える
    let mut st = PhraseDataStock::new(60);
    let mut send = |t: &str| {
        st.set_raw(t.to_string(), None, InputMeter::new(4, 4));
        st.set_recombined(Some(InputMode::Closer), Some(false));
        match st.get_final(0, Some(PhraseAs::Normal)) {
            ElpsMsg::Phr(_, d) => d.head_ties.len(),
            _ => panic!(),
        }
    };
    assert_eq!(send("[_q,s,l,t]"), 1);
    assert_eq!(send("[]"), 0);
}
#[test]
fn part_of_chord_sounds() {
    let mut p = Player::new();
    p.puts(&["[dmso/_qm,x,x,x//]", "play"]);
    p.run_to(4, 0);
    p.assert_all_off();
    let s = p.sounds();
    assert_eq!(s.len(), 3);
    let len = |pc: u8| {
        s.iter()
            .find(|s| s.note % 12 == pc)
            .map(|s| s.off - s.on)
            .unwrap()
    };
    assert!(len(4) > 1920 && len(0) < 1920 && len(7) < 1920, "{s:?}");
}

//*******************************************************************
//          行をまたぐタイ
//*******************************************************************
/// 小節ごとのフレーズを、`!msr` の続きとして鳴らす
fn play_msrs(setup: &[&str], phrs: &[&str]) -> Player {
    let mut txt = String::new();
    for (i, phr) in phrs.iter().enumerate() {
        txt += &format!("!msr({})\n{phr}\n", i + 1);
    }
    let end = phrs.len() as i32 + 1;
    txt += &format!("!msr({end})\n[]\n");
    let mut p = Player::new();
    p.load(&txt);
    p.puts(setup);
    p.puts(&["!t", "play"]);
    p.run_to(end + 2, 0);
    p.assert_all_off();
    p
}
/// 1 行に続けて書いたもの
fn play_line(setup: &[&str], phrs: &[&str]) -> Player {
    let line = phrs
        .iter()
        .map(|p| p.trim_matches(|c| c == '[' || c == ']'))
        .collect::<Vec<_>>()
        .join("/");
    let mut p = Player::new();
    p.puts(setup);
    p.put(&format!("[{line}//]"));
    p.put("play");
    p.run_to(phrs.len() as i32 + 3, 0);
    p.assert_all_off();
    p
}
/// 行を分けると、次の音のオクターブの選び方が変わるので、階名だけで比べる
fn no_oct(p: &Player) -> Vec<Sound> {
    let mut v = p.sounds();
    v.iter_mut().for_each(|s| s.note %= 12);
    v
}
/// pc の階名の音の (鳴り始め, 長さ)
fn len_of(p: &Player, pc: u8) -> Vec<(i32, i32)> {
    p.sounds()
        .iter()
        .filter(|s| s.note % 12 == pc)
        .map(|s| ((s.on + 5) / 10 * 10, s.off - s.on))
        .collect()
}

#[test]
fn split_is_same_as_one_line() {
    for phrs in [
        vec!["[d,r,m,f]", "[_q,s,l,t]"],
        vec!["[do]", "[_q,s,l,t]"],
        vec!["[h'd,vr,m,f,s]", "[_v,l,q,q,q]"],
        vec!["[do]", "[o]", "[o]", "[o]", "[o]", "[_q,s,l,t]"],
        vec!["[hd,dms]", "[_qm,r,x,x]"],
        vec!["[dmso]", "[_mo]", "[_h,r]"],
        vec!["[hr,$dms]", "[_h,r]"],
        vec!["[d,r,m,(2)f]", "[_h,s]"],
        vec!["[d,r,m,f]", "[_h!,s]"],
        vec!["[d,r,m,f]", "[_h~,x]"],
        vec!["[d,r,m,f]", "[..,s]"],
        vec!["[d,r,m,f]", "[_h_e,vs,l,t]"],
        vec!["[d,r,m,f]", "[_h_h_q]", "[s,x,x,x]"],
        vec!["[d,r,m,x]", "[_q,s,l,t]"],
    ] {
        for setup in [
            vec![],
            vec!["set.bpm(60)"],
            vec!["set.bpm(280)"],
            vec!["{V/I}"],
        ] {
            let a = play_line(&setup, &phrs);
            let b = play_msrs(&setup, &phrs);
            assert_same_sounds(&no_oct(&a), &no_oct(&b), 3);
        }
    }
}
#[test]
fn tie_in_live_input() {
    // 手で 1 行ずつ送っても、2 小節のフレーズの後でも同じ
    let mut p = Player::new();
    p.puts(&["[d,r,m,f]", "play"]);
    p.run_to(1, 1000);
    p.put("[_h,qs,l]");
    p.run_to(2, 1000);
    p.put("[x]");
    p.run_to(5, 0);
    p.assert_all_off();
    assert_eq!(p.msrs(1, 5), "drmf/sl//");
    let f = len_of(&p, 5)[0].1;
    assert!((1300..=1440).contains(&f), "{f}");
}
#[test]
fn loop_ties_to_itself() {
    let mut p = Player::new();
    p.puts(&["[_q,s,l,t]", "play"]);
    p.run_to(4, 0);
    p.put("[x//]");
    p.run_to(7, 0);
    p.assert_all_off();
    // 1 周目の頭は休み、t は次の周の頭まで伸びる
    assert_eq!(p.msrs(1, 4), "slt/slt/slt");
    for (on, len) in len_of(&p, 11).iter().take(3) {
        assert_eq!(on % 1920, 1440);
        assert!(*len > 800, "{len}");
    }
}
#[test]
fn tie_after_no_loop_and_nobar() {
    let mut p = Player::new();
    p.puts(&["[d,r,m,f//]", "play"]);
    p.run_to(1, 1000);
    p.put("[_h,qs,l]");
    p.run_to(3, 0);
    assert!(len_of(&p, 5)[0].1 > 1300);
    // 間が空いていれば、つながらない
    let mut p = Player::new();
    p.puts(&["[d,r,m,f//]", "play"]);
    p.run_to(2, 1000);
    p.put("[_h,qs,l//]");
    p.run_to(5, 0);
    p.assert_all_off();
    assert_eq!(p.msrs(1, 5), "drmf//sl/");
    assert!(len_of(&p, 5)[0].1 <= 480);
    // nobar() は、鳴り終わった直後につながる
    let mut p = Player::new();
    p.puts(&["[d,r,m].nobar()", "play"]);
    p.run_to(1, 100);
    p.put("[_q,s,l].nobar()");
    p.run_to(2, 1900);
    let m = len_of(&p, 4)[0];
    assert!(m.0 == 960 && m.1 > 800, "{m:?}");
}
#[test]
fn rest_when_not_connected() {
    // (前のフレーズ, 次のフレーズ): 前の音は伸びず、次の頭は休む
    for (a, b) in [
        ("[d,r,m,f!]", "[_h,qs,l]"),
        ("[d,r,m,f].stacc(50)", "[_h,qs,l]"),
        ("[d,r,m,f]", "[A3:s,l/_h,qs,l]"),
        ("[d,r,m,qf_e]", "[A4:_q/x]"),
        ("[d,r,m,f]", "[_hs,qs,l]"),
    ] {
        let p = play_msrs(&[], &[a, b]);
        assert!(len_of(&p, 5)[0].1 <= 480, "{a} {b}: {:?}", p.sounds());
    }
    // Dynamic Pattern
    for ptn in ["[hCls(),Cls()]", "[hArp(),Arp()]"] {
        let a = play_msrs(&["{I}"], &[ptn, "[_h,qs,l]"]);
        let b = play_msrs(&["{I}"], &[ptn, "[hx,qs,l]"]);
        assert!(a.sounds().len() > 4);
        assert_same_sounds(&a.sounds(), &b.sounds(), 3);
    }
    // 途中からの再生
    let mut p = Player::new();
    p.load("!msr(1)\n[d,r,m,f]\n!msr(2)\n[_h,qs,l]\n!msr(3)\n[]\n");
    p.puts(&["!msr(2)", "resume"]);
    p.run_to(4, 0);
    assert_eq!(p.msrs(2, 4), "sl/");
}
#[test]
fn chase_does_not_tie() {
    let mut p = Player::new();
    p.puts(&["[d,r,m,f]", "play"]);
    p.run_to(2, 200);
    p.put("[_h,qs,l]>");
    p.run_to(2, 1900);
    // 1 小節目の f は伸びず、鳴っている d は、もとの長さで終わる
    assert!(len_of(&p, 5)[0].1 <= 480);
    assert!(len_of(&p, 0)[1].1 <= 480);
    assert_eq!(p.msrs(2, 3), "dsl");
}
#[test]
fn replaced_before_start() {
    // 次のフレーズを作ったあとで差し替えると、伸ばした音が元に戻る
    for (a, len) in [("[d,r,m,f]", 480), ("[do]", 1920)] {
        for (cmd, ons) in [("[s,s,s,s]", "ssss"), ("[]", "")] {
            let mut p = Player::new();
            p.puts(&[a, "play"]);
            p.run_to(1, 100);
            p.put("[_h,l,l]");
            p.run_to(1, 1700);
            p.put(cmd);
            p.run_to(4, 0);
            assert_eq!(p.msrs(2, 3), ons, "{a} {cmd}");
            let s = p.sounds();
            let last = s.iter().rfind(|s| s.on < 1900).unwrap();
            assert!(last.off - last.on <= len, "{a} {cmd} {last:?}");
        }
    }
}
#[test]
fn resend_keeps_ties() {
    // 伸びている間に bpm やオクターブを変えても、つながったまま
    for cmd in ["set.bpm(130)", "set.oct(+1)"] {
        for at in [(1, 1700), (2, 300), (3, 300), (3, 1700)] {
            let mut p = Player::new();
            p.puts(&["[do]", "play"]);
            p.run_to(1, 300);
            p.put("[o/o/_h,s]");
            p.run_to(at.0, at.1);
            p.put(cmd);
            p.run_to(4, 1900);
            let d = len_of(&p, 0)[0].1;
            assert!((6400..=6720).contains(&d), "{cmd} {at:?} {d}");
        }
    }
}
#[test]
fn variation_ties() {
    // Normal → variation → Normal
    let mut p = Player::new();
    p.puts(&["@1=[_h,qs,l]", "[_q,d,r,m]", "{X/X@1/X/X}", "play"]);
    p.run_to(4, 0);
    assert_eq!(p.msrs(1, 4), "drm/sl/drm");
    assert!(len_of(&p, 4)[0].1 > 1300, "{:?}", len_of(&p, 4));
    assert!(len_of(&p, 9)[0].1 > 800, "{:?}", len_of(&p, 9));
}
#[test]
fn stop_during_tie() {
    let mut p = Player::new();
    p.puts(&["[do]", "play"]);
    p.run_to(1, 300);
    p.put("[o]");
    p.run_to(3, 300);
    p.put("stop");
    p.idle(50);
    p.assert_all_off();
}
#[test]
fn tie_in_other_parts() {
    for part in ["L1", "R2", "V1"] {
        let a = play_msrs(&[part], &["[d,r,m,f]", "[_h,qs,l]"]);
        let f = len_of(&a, 5);
        assert!(f.len() == 1 && f[0].1 > 1300, "{part}: {:?}", a.sounds());
    }
}
#[test]
fn late_sending() {
    // 送るのが遅れて途中から始まるときは、休む。鳴りっぱなしにもならない
    let mut p = Player::new();
    p.load("!msr(1)\n[do]\n!msr(2)\n[_h,qs,l]\n!msr(3)\n[]\n");
    p.puts(&["!t", "play"]);
    p.set_stalled(true);
    p.run_to(2, 300);
    p.set_stalled(false);
    p.run_to(5, 0);
    p.assert_all_off();
    assert!(len_of(&p, 0)[0].1 <= 1920);
}
