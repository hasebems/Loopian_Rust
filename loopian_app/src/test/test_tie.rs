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
