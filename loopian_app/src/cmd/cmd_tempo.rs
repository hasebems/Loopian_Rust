//  Created by Hasebe Masahiko on 2026/12/29.
//  Copyright (c) 2026 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use super::cmdparse::*;
use super::seq_stock::InputMeter;
use crate::common::lpnlib::*;
use crate::common::txt_common::*;

//*******************************************************************
//          テンポを変えるコマンド（set.bpm / fermata / rit）
//*******************************************************************
/// 拍の書式 `N`・`N:a/b`（N 拍目 + a/b 拍）を読む
fn parse_beat(prm: &str, meter: InputMeter) -> Result<BeatPos, CmdError> {
    let num = |txt: &str| txt.parse::<i16>().map_err(|_| CmdError::BadNumber);
    let pos = match prm.split_once(':') {
        Some((beat, frac)) => {
            let (a, b) = frac.split_once('/').ok_or(CmdError::BadNumber)?;
            BeatPos {
                beat: num(beat)?,
                num: num(a)?,
                den: num(b)?,
            }
        }
        None => BeatPos::beat(num(prm)?),
    };
    let in_beat = (0..pos.den).contains(&pos.num);
    if in_beat && (1..=meter.to_meter()[0]).contains(&pos.beat) {
        Ok(pos)
    } else {
        Err(CmdError::BadNumber)
    }
}
/// fermata の秒数を、ms にして返す
fn parse_sec(prm: &str) -> Result<u32, CmdError> {
    match prm.parse::<f32>() {
        Ok(sec) if sec > 0.0 && sec <= 600.0 => Ok((sec * 1000.0).round() as u32),
        _ => Err(CmdError::BadNumber),
    }
}
fn parse_bpm(prm: &str) -> Result<i16, CmdError> {
    prm.parse::<i16>().map_err(|_| CmdError::BadNumber)
}
/// `.beat(..)` だけが続くコマンドの、拍を読む。続くものがなければ None
fn parse_only_beat(tokens: &[String], meter: InputMeter) -> Result<Option<BeatPos>, CmdError> {
    match tokens {
        [] => Ok(None),
        [one] => match separate_cmnd_and_str(one) {
            Some(("beat", prm)) => parse_beat(prm, meter).map(Some),
            _ => Err(CmdError::UnknownCommand),
        },
        _ => Err(CmdError::UnknownCommand),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct RitCmd {
    strength: RitStrength,
    bar: i16, // 入力値より 1 小さい
    from: Option<BeatPos>,
    to: Option<BeatPos>,
    after: RitAfter,
}
impl RitCmd {
    /// tokens: `rit` より後
    fn parse(tokens: &[String], meter: InputMeter) -> Result<Self, CmdError> {
        let mut cmd = Self {
            strength: RitStrength::Nrm,
            bar: 0,
            from: None,
            to: None,
            after: RitAfter::Atmp,
        };
        let mut bpm = None;
        let mut hold = None;
        for token in tokens {
            match separate_cmnd_and_str(token) {
                Some(("bar", prm)) => cmd.bar = (prm.parse::<i16>().unwrap_or(0) - 1).max(0),
                Some(("from", prm)) => cmd.from = Some(parse_beat(prm, meter)?),
                Some(("beat", prm)) => cmd.to = Some(parse_beat(prm, meter)?),
                Some(("fermata", prm)) => hold = Some(parse_sec(prm)?),
                Some(("bpm", prm)) => {
                    bpm = Some(parse_bpm(prm)?);
                    cmd.after = RitAfter::Bpm(parse_bpm(prm)?);
                }
                _ => match token.as_str() {
                    "molto" => cmd.strength = RitStrength::Mlt,
                    "poco" => cmd.strength = RitStrength::Poco,
                    "fermata" => cmd.after = RitAfter::Fermata,
                    "fine" => cmd.after = RitAfter::Fine,
                    _ => (),
                },
            }
        }
        if let Some(ms) = hold {
            if cmd.after == RitAfter::Fine {
                return Err(CmdError::BadTempoComb);
            }
            cmd.after = RitAfter::Hold { ms, bpm };
        }
        if let Some(to) = cmd.to {
            if matches!(cmd.after, RitAfter::Fermata | RitAfter::Fine) {
                return Err(CmdError::BadTempoComb);
            }
            let tick = |pos: BeatPos| pos.tick_in_msr(meter.tick_for_beat);
            if cmd.bar == 0 && tick(to) <= tick(cmd.from.unwrap_or(BeatPos::TOP)) {
                return Err(CmdError::BadNumber);
            }
            if tick(to) == 0 {
                // 最後の小節の頭 = その前の小節の終わり
                cmd.bar -= 1;
                cmd.to = None;
            }
        }
        Ok(cmd)
    }
}

/// 途中の小節から再生を始めるとき、前の小節で変えたテンポ
#[derive(Default)]
pub struct PastTempo {
    list: Vec<((i16, i32), i16)>, // ((何小節あとか, 小節内 tick), bpm)
}
impl PastTempo {
    /// 前の小節の、テンポを変える行を足す
    pub(super) fn add(&mut self, tokens: &[String], meter: InputMeter) {
        let tick = |pos: BeatPos| pos.tick_in_msr(meter.tick_for_beat);
        match tokens[0].as_str() {
            "set" => {
                if let Some(("bpm", prm)) = separate_cmnd_and_str(&tokens[1])
                    && let Ok(bpm) = parse_bpm(prm)
                    && let Ok(Some(pos)) = parse_only_beat(&tokens[2..], meter)
                {
                    self.list.push(((0, tick(pos)), bpm));
                }
            }
            "rit" => {
                if let Ok(cmd) = RitCmd::parse(&tokens[1..], meter)
                    && let RitAfter::Bpm(bpm) | RitAfter::Hold { bpm: Some(bpm), .. } = cmd.after
                {
                    let at = cmd.to.map_or((cmd.bar + 1, 0), |to| (cmd.bar, tick(to)));
                    self.list.push((at, bpm));
                }
            }
            _ => (),
        }
    }
    /// その小節で最後に変わったテンポ
    pub(super) fn last(&self) -> Option<i16> {
        self.list.iter().max_by_key(|(at, _)| *at).map(|x| x.1)
    }
}

impl LoopianCmd {
    /// 小節の予定から実行しているときは、その小節。手入力なら None（次の小節）
    fn tempo_msr(&self) -> Option<i32> {
        self.sched_start.map(|s| s.msr)
    }
    /// 拍を指定したものは、再生していないと、どこから効くかが決まらない
    fn check_playing(&self) -> Result<(), CmdError> {
        if self.during_play {
            Ok(())
        } else {
            Err(CmdError::NotPlaying)
        }
    }
    /// `set.bpm(B)`・`set.bpm(B).beat(N)`
    pub(super) fn cmd_set_bpm(&mut self, tokens: &[String]) -> Result<String, CmdError> {
        let (_, prm) = separate_cmnd_and_str(&tokens[0]).ok_or(CmdError::UnknownCommand)?;
        let bpm = parse_bpm(prm)?;
        let beat = parse_only_beat(&tokens[1..], self.dtstk.meter)?;
        if beat.is_some() {
            self.check_playing()?;
        }
        self.dtstk.change_bpm(bpm);
        let at = MsrPos {
            msr: self.tempo_msr(),
            pos: beat.unwrap_or(BeatPos::TOP),
        };
        self.sndr
            .send_msg_to_elapse(ElpsMsg::Set(MsgSet::BpmAt(at, bpm)));
        Ok("BPM has changed!".to_string())
    }
    /// `fermata`・`fermata(S)`・`fermata(S).beat(N)`
    pub(super) fn cmd_fermata(&mut self, tokens: &[String]) -> Result<String, CmdError> {
        let ms = match separate_cmnd_and_str(&tokens[0]) {
            Some((_, prm)) => Some(parse_sec(prm)?),
            None => None,
        };
        let beat = parse_only_beat(&tokens[1..], self.dtstk.meter)?;
        if beat.is_some() && ms.is_none() {
            return Err(CmdError::BadTempoComb);
        }
        if ms.is_some() {
            self.check_playing()?;
        }
        let at = MsrPos {
            msr: self.tempo_msr(),
            pos: beat.unwrap_or(BeatPos::TOP),
        };
        self.sndr
            .send_msg_to_elapse(ElpsMsg::Rit(MsgRit::Fermata { at, ms }));
        Ok("Will stop!".to_string())
    }
    /// tokens: `rit` より後
    pub(super) fn cmd_rit(&mut self, tokens: &[String]) -> Result<String, CmdError> {
        let cmd = RitCmd::parse(tokens, self.dtstk.meter)?;
        let msr = self.tempo_msr();
        // 手入力で位置を指定しないものは、次の拍からすぐに始める
        let from = (msr.is_some() || cmd.from.is_some() || cmd.to.is_some()).then(|| MsrPos {
            msr,
            pos: cmd.from.unwrap_or(BeatPos::TOP),
        });
        if from.is_some() {
            self.check_playing()?;
        }
        println!("Rit: {cmd:?}");
        self.sndr.send_msg_to_elapse(ElpsMsg::Rit(MsgRit::Strength {
            strength: cmd.strength,
            bar: cmd.bar,
            after: cmd.after,
            from,
            to: cmd.to,
        }));
        Ok(if cmd.after == RitAfter::Fine {
            "rit. has started and will be ended!".to_string()
        } else {
            "rit. has started!".to_string()
        })
    }
}
