#![cfg(test)]
#![allow(dead_code)]
//! 模擬時計で、入力から Note On / Off までを通して動かす
use crate::cmd::input_txt::InputText;
use crate::elapse::meter_map::AbsTick;
use crate::elapse::stack_elapse::ElapseStack;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use crate::common::lpnlib::{ElpsMsg, UiMsg};

/// 鳴った音
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    pub ch: u8,
    pub note: u8,
    pub on: i32,  // 小節 1 の頭からの tick（4/4 で数える）
    pub off: i32, // 止まらなければ i32::MAX
}

pub struct Player {
    pub itxt: InputText,
    st: ElapseStack,
    rx: Receiver<ElpsMsg>,
    uirx: Receiver<UiMsg>,
    now: Instant,
    ms: u64,
    stalled: bool,
}
impl Player {
    /// 画面の更新の間隔（自動の送り出しは、画面の更新ごとに行う）
    const FRAME_MS: u64 = 16;

    pub fn new() -> Self {
        let (tx, rx) = channel();
        let (ui, uirx) = channel();
        Self {
            itxt: InputText::new(tx),
            st: ElapseStack::without_midi(ui),
            rx,
            uirx,
            now: Instant::now(),
            ms: 0,
            stalled: false,
        }
    }
    /// 入力する（`!` で始まるコマンドも使える）。返事の最後の行を返す
    pub fn put(&mut self, cmd: &str) -> String {
        self.itxt.set_command(cmd.to_string(), &mut Vec::new());
        self.itxt
            .get_scroll_lines()
            .last()
            .map_or(String::new(), |l| l.2.clone())
    }
    pub fn puts(&mut self, cmds: &[&str]) {
        for c in cmds {
            self.put(c);
        }
    }
    /// ファイルを読み込んだことにする（このあと `!t` などが使える）
    pub fn load(&mut self, content: &str) {
        self.itxt.set_loaded_text("test".to_string(), content);
    }
    /// 送り出し（画面の更新）を止める・再開する
    pub fn set_stalled(&mut self, stalled: bool) {
        self.stalled = stalled;
    }
    /// 今までに鳴った音を忘れる
    pub fn clear_log(&mut self) {
        self.st.midi_log.clear();
    }
    /// 鳴った音を忘れて、play か resume で再生し直す
    pub fn restart(&mut self, cmd: &str) {
        self.clear_log();
        self.put(cmd);
        self.idle(20);
    }
    fn step(&mut self) {
        self.now += Duration::from_millis(1);
        self.ms += 1;
        while let Ok(m) = self.rx.try_recv() {
            self.st.periodic_at(Ok(m), self.now);
        }
        self.st.periodic_at(Err(TryRecvError::Empty), self.now);
        if self.ms.is_multiple_of(Self::FRAME_MS) && !self.stalled {
            while let Ok(m) = self.uirx.try_recv() {
                self.itxt.sync_during_play(&m);
            }
            self.itxt.auto_load_command(&mut Vec::new());
        }
    }
    /// from から to の前までの小節で出た Damper の数を、小節ごとに返す（4/4 で数える）
    pub fn dampers(&self, from: i32, to: i32) -> Vec<usize> {
        let msrs: Vec<i32> = self
            .st
            .midi_log
            .iter()
            .filter(|(_, sts, d1)| sts & 0xf0 == 0xb0 && *d1 == 0x40)
            .map(|(t, ..)| (*t - AbsTick::new(0)) / 1920)
            .collect();
        (from..to)
            .map(|m| msrs.iter().filter(|x| **x == m).count())
            .collect()
    }
    /// (小節, 小節内 tick)。再生していなければ (0, 0)
    pub fn pos(&self) -> (i32, i32) {
        let t = self.st.tg().get_crnt_tick();
        (t.msr, t.tick_in_msr)
    }
    /// msr 小節目の tick に着いた時刻（ms）と、そのときのテンポ
    pub fn reach(&mut self, msr: i32, tick: i32) -> (i32, i16) {
        self.run_to(msr, tick);
        (self.ms as i32, self.st.tg().get_real_bpm())
    }
    /// msr 小節目の tick まで進める
    pub fn run_to(&mut self, msr: i32, tick: i32) {
        for _ in 0..200_000 {
            if self.pos() >= (msr, tick) && !self.st.tg().in_start_margin() {
                return;
            }
            self.step();
        }
        panic!("{msr}:{tick} に着かない（今 {:?}）", self.pos());
    }
    /// 再生が止まっているときに、時間だけ進める
    pub fn idle(&mut self, ms: u64) {
        for _ in 0..ms {
            self.step();
        }
    }
    /// 鳴った音を、鳴り始めの順に返す
    pub fn sounds(&self) -> Vec<Sound> {
        let top = AbsTick::new(1920);
        let mut out: Vec<Sound> = Vec::new();
        let mut on: HashMap<(u8, u8), usize> = HashMap::new();
        for (t, sts, note) in self.st.midi_log.iter() {
            let key = (sts & 0x0f, *note);
            match sts & 0xf0 {
                0x90 => {
                    on.insert(key, out.len());
                    out.push(Sound {
                        ch: key.0,
                        note: *note,
                        on: *t - top,
                        off: i32::MAX,
                    });
                }
                0x80 => {
                    if let Some(i) = on.remove(&key) {
                        out[i].off = *t - top;
                    }
                }
                _ => (),
            }
        }
        out
    }
    /// 鳴った音を (小節, tick, 階名) で並べる
    /// （4/4 で数え、tick は 1ms の刻みの誤差を消すため 10 に丸める。階名はオクターブを区別しない）
    pub fn ons(&self) -> Vec<(i32, i32, char)> {
        const DOREMI: [char; 12] = ['d', '1', 'r', '3', 'm', 'f', '6', 's', '8', 'l', 'a', 't'];
        self.sounds()
            .iter()
            .map(|s| {
                let t = (s.on + 5).div_euclid(10) * 10;
                let nt = DOREMI[(s.note % 12) as usize];
                (t.div_euclid(1920) + 1, t.rem_euclid(1920), nt)
            })
            .collect()
    }
    /// from から to の前までの小節で鳴り始めた音の階名を、小節ごとに `/` で区切って並べる
    pub fn msrs(&self, from: i32, to: i32) -> String {
        let ons = self.ons();
        (from..to)
            .map(|m| ons.iter().filter(|o| o.0 == m).map(|o| o.2).collect())
            .collect::<Vec<String>>()
            .join("/")
    }
    /// 鳴りっぱなしの音がないことを確かめる
    pub fn assert_all_off(&self) {
        for s in self.sounds() {
            assert!(s.off != i32::MAX, "鳴りっぱなし: {s:?}");
        }
    }
    /// msr 小節目より前に鳴り始めた音が、長すぎずに止まったことを確かめる
    pub fn assert_all_off_before(&self, msr: i32) {
        let top = (msr - 1) * 1920;
        for s in self.sounds().iter().filter(|s| s.on < top - 10) {
            assert!(s.off <= top + 10, "止まらない: {s:?}");
        }
    }
}
/// 2 つの鳴り方が、1ms の刻みの誤差（tol tick）のほかは同じことを確かめる
pub fn assert_same_sounds(a: &[Sound], b: &[Sound], tol: i32) {
    let sorted = |v: &[Sound]| {
        let mut v = v.to_vec();
        v.sort_by_key(|s| (s.ch, s.note, s.on));
        v
    };
    let (a, b) = (sorted(a), sorted(b));
    let same = a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(x, y)| {
            (x.ch, x.note) == (y.ch, y.note)
                && (x.on - y.on).abs() <= tol
                && (x.off as i64 - y.off as i64).abs() <= tol as i64
        });
    assert!(same, "違う鳴り方\n a: {a:?}\n b: {b:?}");
}
