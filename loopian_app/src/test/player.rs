#![cfg(test)]
#![allow(dead_code)]
//! 模擬時計で、入力から Note On / Off までを通して動かす
use crate::cmd::input_txt::InputText;
use crate::elapse::meter_map::AbsTick;
use crate::elapse::stack_elapse::ElapseStack;
use crate::graphic::guiev::GuiEv;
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
    guiev: GuiEv,
    rx: Receiver<ElpsMsg>,
    uirx: Receiver<UiMsg>,
    now: Instant,
    ms: u64,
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
            guiev: GuiEv::new(false),
            rx,
            uirx,
            now: Instant::now(),
            ms: 0,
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
    fn step(&mut self) {
        self.now += Duration::from_millis(1);
        self.ms += 1;
        while let Ok(m) = self.rx.try_recv() {
            self.st.periodic_at(Ok(m), self.now);
        }
        self.st.periodic_at(Err(TryRecvError::Empty), self.now);
        if self.ms.is_multiple_of(Self::FRAME_MS) {
            while let Ok(m) = self.uirx.try_recv() {
                self.itxt.sync_during_play(&m);
                self.guiev.set_indicator(m, String::new());
            }
            self.itxt.auto_load_command(&self.guiev, &mut Vec::new());
        }
    }
    /// (小節, 小節内 tick)。再生していなければ (0, 0)
    pub fn pos(&self) -> (i32, i32) {
        let t = self.st.tg().get_crnt_tick();
        (t.msr, t.tick_in_msr)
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
