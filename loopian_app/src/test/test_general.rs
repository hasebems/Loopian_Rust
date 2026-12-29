#![cfg(test)]
#[test]
fn general1() {
    let (txmsg, _rxmsg) = std::sync::mpsc::channel();
    //let (_txui, rxui) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("ABC").unwrap().0,
        "what?".to_string()
    );
}
#[test]
fn pedal() {
    use crate::common::lpnlib::{ElpsMsg::*, *};
    use std::sync::mpsc::TryRecvError;

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    //let (_txui, rxui) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("[d].dmp(off)").unwrap().0,
        "Set Phrase!".to_string()
    );
    loop {
        // message 受信処理
        match rxmsg.try_recv() {
            Ok(n) => match n {
                Ctrl(_m0) => {
                    break;
                }
                Phr(_m0, dt) => {
                    assert_eq!(
                        dt.evts[0],
                        PhrEvt::Note(NoteEvt {
                            tick: 0,
                            dur: 480,
                            note: NoteNum::Num(60),
                            floating: false,
                            amp: Amp::default(),
                            trns: TrnsType::Com,
                            artic: 100,
                        })
                    );
                }
                _ => {}
            },
            Err(TryRecvError::Disconnected) => panic!(),
            Err(TryRecvError::Empty) => break,
        }
    }
}

#[test]
fn shortcut_phrase_chain() {
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("L1.[d].dmp(off)").unwrap().0,
        "Set Phrase!".to_string()
    );

    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg
            && part == LEFT1 as i16
        {
            found = true;
            assert_eq!(dt.evts.len(), 1);
        }
    }
    assert!(found);
}

#[test]
fn additional_phrase_with_part_prefix() {
    // L1.[aaa]+ の後に、続きは素の [...] のみで閉じる。
    // 閉じる側の入力に part 指定を伴わなくても、開始時の L1 へ結合される。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("L1.[d,r,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[m,f]").unwrap().0,
        "Set Phrase!".to_string()
    );

    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg
            && part == LEFT1 as i16
        {
            found = true;
            assert_eq!(dt.evts.len(), 4);
        }
    }
    assert!(found);
}

#[test]
fn additional_phrase_multi_part_no_double_concat() {
    // L.[...]+ のように複数パート一括指定でも、文字列が二重連結されない。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("L.[d,r,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[m,f]").unwrap().0,
        "Set Phrase!".to_string()
    );

    let mut left1_found = false;
    let mut left2_found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg {
            if part == LEFT1 as i16 {
                left1_found = true;
                assert_eq!(dt.evts.len(), 4);
            } else if part == LEFT2 as i16 {
                left2_found = true;
                assert_eq!(dt.evts.len(), 4);
            }
        }
    }
    assert!(left1_found && left2_found);
}

#[test]
fn additional_phrase_pending_mismatch_keeps_pending() {
    // 保留中に、明示的な宛先を伴う「閉じ」入力が来たらエラーになり、
    // 保留バッファ自体は破棄されない(素の [...] で正しく閉じ直せる)。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("L1.[d,r,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    // 明示的な宛先(L2.)を伴う「閉じ」入力はエラー
    assert_eq!(
        cmd.put_and_get_responce("L2.[m,f]").unwrap().0,
        "Unfinished phrase input! Close it with a plain [...] first.".to_string()
    );
    // 保留は破棄されていないので、素の [...] で正しく閉じられる
    assert_eq!(
        cmd.put_and_get_responce("[m,f]").unwrap().0,
        "Set Phrase!".to_string()
    );

    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg
            && part == LEFT1 as i16
        {
            found = true;
            assert_eq!(dt.evts.len(), 4);
        }
    }
    assert!(found);
}

#[test]
fn additional_phrase_explicit_open_replaces_pending() {
    // 保留中に、別の明示的な宛先を伴う新規オープンが来たら、
    // 前の未完成バッファは破棄され、新しい方に差し替わる。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("L1.[d,r,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("L2.[m,f,]+").unwrap().0,
        "Discarded unfinished phrase input, started a new one!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[s]").unwrap().0,
        "Set Phrase!".to_string()
    );

    let mut left1_found = false;
    let mut left2_found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg {
            if part == LEFT1 as i16 {
                left1_found = true;
            } else if part == LEFT2 as i16 {
                left2_found = true;
                assert_eq!(dt.evts.len(), 3);
            }
        }
    }
    // L1 宛の未完成バッファは破棄されたので、送信されない
    assert!(!left1_found);
    assert!(left2_found);
}

#[test]
fn additional_phrase_chain_three_times() {
    // [aaa]+ → [bbb]+ → [ccc] のように、素の [...]+ を連続して
    // 何度でも同じバッファへ連結できる(多段連結)。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("L1.[d,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[r,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[m]").unwrap().0,
        "Set Phrase!".to_string()
    );

    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg
            && part == LEFT1 as i16
        {
            found = true;
            assert_eq!(dt.evts.len(), 3);
        }
    }
    assert!(found);
}

#[test]
fn measure_phrase_with_plus() {
    // @msr(M)=[...]+ も、他の経路と同じ汎用機構でそのまま動く。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("@msr(2)=[d,r,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[m,f]").unwrap().0,
        "Set Phrase!".to_string()
    );
    // 小節の予定に入るだけで、まだ送られない
    assert!(rxmsg.try_recv().is_err());

    // その小節から始めると、始める前に送られる
    cmd.put_and_get_responce("set.msr(2)");
    cmd.put_and_get_responce("resume");
    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg
            && part == RIGHT1 as i16
        {
            found = true;
            assert_eq!(dt.vari, PhraseAs::Normal);
            assert_eq!(dt.start, PhrStart::Past { tick: 0, msr: 0 });
            assert_eq!(dt.evts.len(), 4);
        }
    }
    assert!(found);
}

#[test]
fn shared_variation_across_parts() {
    // @1=[...]+ → [...] で共有 Variation を設定した時点では、
    // どのパートの elapse にも送信されない。
    // Composition で {X@1} と参照された時点で、そのパートへ初めて送信される。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("@1=[d,r,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[m,f]").unwrap().0,
        "Set Variation Phrase!".to_string()
    );
    // まだ elapse には送られていない
    assert!(rxmsg.try_recv().is_err());

    // デフォルトのカレントパート(right1)で Composition から @1 を参照する
    assert_eq!(
        cmd.put_and_get_responce("{X@1}").unwrap().0,
        "Set Composition!".to_string()
    );

    let mut found_cmp = false;
    let mut found_vari = false;
    while let Ok(msg) = rxmsg.try_recv() {
        match msg {
            Cmp(part, _dt) if part == RIGHT1 as i16 => found_cmp = true,
            Phr(part, dt) if part == RIGHT1 as i16 => {
                found_vari = true;
                assert_eq!(dt.vari, PhraseAs::Variation(1));
                assert_eq!(dt.evts.len(), 4);
            }
            _ => {}
        }
    }
    assert!(found_cmp);
    assert!(found_vari);
}

#[test]
fn variation_update_resends_to_subscribed_part() {
    // {X@1} で @1 を参照済みのパートは、後から @1=[...] を変更した際、
    // Composition を再指定しなくても自動的に再送される。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("@1=[d,r,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[m,f]").unwrap().0,
        "Set Variation Phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("R1.{X@1}").unwrap().0,
        "Set Composition!".to_string()
    );
    // R1 が @1 を参照した時点の初回送信を読み捨てる
    while rxmsg.try_recv().is_ok() {}

    // @1 の内容を更新する。Composition の再指定は行わない。
    assert_eq!(
        cmd.put_and_get_responce("@1=[s,]+").unwrap().0,
        "Keep Phrase as being unified phrase!".to_string()
    );
    assert_eq!(
        cmd.put_and_get_responce("[l]").unwrap().0,
        "Set Variation Phrase!".to_string()
    );

    // R1 へ自動的に再送されているはず
    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg
            && part == RIGHT1 as i16
        {
            found = true;
            assert_eq!(dt.vari, PhraseAs::Variation(1));
            assert_eq!(dt.evts.len(), 2);
        }
    }
    assert!(found);
}

#[test]
fn variation_update_no_resend_after_clear_part() {
    // `clear.R1` のようにパート単体をクリアすると、そのパートの
    // Composition も {} にリセットされる。この時、@n の購読情報も
    // 一緒に外れるので、以後 @n=[...] を変更しても R1 へは送られない。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    cmd.put_and_get_responce("@1=[d,r,]+");
    cmd.put_and_get_responce("[m,f]");
    cmd.put_and_get_responce("R1.{X@1}");
    while rxmsg.try_recv().is_ok() {}

    assert_eq!(
        cmd.put_and_get_responce("clear.R1").unwrap().0,
        "part R1 data erased!".to_string()
    );
    while rxmsg.try_recv().is_ok() {}

    // @1 を更新しても、clear 済みの R1 へはもう送られない
    cmd.put_and_get_responce("@1=[s,]+");
    cmd.put_and_get_responce("[l]");

    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, dt) = msg
            && part == RIGHT1 as i16
            && dt.vari == PhraseAs::Variation(1)
        {
            found = true;
        }
    }
    assert!(!found);
}

#[test]
fn variation_update_no_resend_after_unsubscribe() {
    // パートの Composition が @n を参照しなくなったら、以後 @n=[...] を
    // 変更してもそのパートへは再送されない。
    use crate::common::lpnlib::{ElpsMsg::*, *};

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    cmd.put_and_get_responce("@1=[d,r,]+");
    cmd.put_and_get_responce("[m,f]");
    cmd.put_and_get_responce("R1.{X@1}");
    while rxmsg.try_recv().is_ok() {}

    // R1 の Composition を @1 を参照しない内容に変更する
    assert_eq!(
        cmd.put_and_get_responce("R1.{X}").unwrap().0,
        "Set Composition!".to_string()
    );
    while rxmsg.try_recv().is_ok() {}

    // @1 を更新しても、もう R1 へは送られない
    cmd.put_and_get_responce("@1=[s,]+");
    cmd.put_and_get_responce("[l]");

    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(part, _dt) = msg
            && part == RIGHT1 as i16
        {
            found = true;
        }
    }
    assert!(!found);
}

#[test]
fn flow_composition_shortcut() {
    use crate::common::lpnlib::ElpsMsg::*;

    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);

    assert_eq!(
        cmd.put_and_get_responce("FLOW.{I,IV,V,I}").unwrap().0,
        "Set Composition!".to_string()
    );

    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Cmp(_part, dt) = msg {
            found = true;
            assert!(!dt.evts.is_empty());
        }
    }
    assert!(found);
}

/// 拍子を決めてからフレーズを入れ、応答と、elapse に送られたフレーズの auftakt を返す
fn input_auftakt_phrase(meter: &str, phrase: &str) -> (String, Option<i16>) {
    use crate::common::lpnlib::ElpsMsg::*;
    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
    cmd.put_and_get_responce(&format!("set.meter({meter})"));
    while rxmsg.try_recv().is_ok() {}
    let res = cmd.put_and_get_responce(phrase).unwrap().0;
    let mut auftakt = None;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(_, dt) = msg {
            auftakt = Some(dt.auftakt);
        }
    }
    (res, auftakt)
}

#[test]
fn auftakt_within_measure() {
    // 弱起の開始 (n − 1) × 480 が 1 小節の中にある An: だけを受け付ける（tick_elapse261127.md 4.2）
    let ok = |m, p, a| {
        assert_eq!(
            input_auftakt_phrase(m, p),
            ("Set Phrase!".to_string(), Some(a)),
            "{m} {p}"
        )
    };
    let ng = |m, p| {
        assert_eq!(
            input_auftakt_phrase(m, p),
            ("Auftakt beat is out of the measure!".to_string(), None),
            "{m} {p}"
        )
    };
    // 弱起のあとの音が小節からはみ出すと警告が出るので、はみ出さない入力にする
    ok("4/4", "[A2:ed]", 2);
    ok("4/4", "[A3:ed]", 3);
    ok("4/4", "[A4:ed]", 4);
    ng("4/4", "[A5:d,r,m]");
    ok("3/4", "[A3:ed]", 3);
    ng("3/4", "[A4:d,r,m]");
    ok("3/8", "[A2:ed]", 2);
    ng("3/8", "[A3:d,r,m]");
    ok("6/8", "[A3:ed]", 3);
    ng("6/8", "[A4:d,r,m]");
    // A0, A1 は弱起ではないので、属性を付けずに送る
    ok("4/4", "[A1:ed]", 0);
    ok("4/4", "[A0:ed]", 0);
}

#[test]
fn auftakt_a1_is_same_as_plain() {
    use crate::common::lpnlib::ElpsMsg::*;
    let evts = |phrase: &str| {
        let (txmsg, rxmsg) = std::sync::mpsc::channel();
        let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
        cmd.put_and_get_responce(phrase);
        let mut ret = None;
        while let Ok(msg) = rxmsg.try_recv() {
            if let Phr(_, dt) = msg {
                ret = Some((dt.whole_tick, dt.auftakt, dt.evts));
            }
        }
        ret.unwrap()
    };
    assert_eq!(evts("[A1:d,r,m]"), evts("[d,r,m]"));
    assert_eq!(evts("[A0:d,r,m]"), evts("[d,r,m]"));
}

#[test]
fn rejected_auftakt_keeps_previous_phrase() {
    use crate::common::lpnlib::ElpsMsg::*;
    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
    cmd.put_and_get_responce("[d,r,m]");
    while rxmsg.try_recv().is_ok() {}
    assert_eq!(
        cmd.put_and_get_responce("[A5:d]").unwrap().0,
        "Auftakt beat is out of the measure!".to_string()
    );
    // 何も送らない
    assert!(rxmsg.try_recv().is_err());
    // オクターブを変えると入力パートのフレーズが送り直される。前のフレーズが残っている
    cmd.put_and_get_responce("set.oct(+1)");
    let mut found = false;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(_, dt) = msg
            && dt.vari == crate::common::lpnlib::PhraseAs::Normal
        {
            found = true;
            assert_eq!(dt.evts.len(), 3);
        }
    }
    assert!(found);

    // @n= も同じ
    assert_eq!(
        cmd.put_and_get_responce("@1=[A5:d]").unwrap().0,
        "Auftakt beat is out of the measure!".to_string()
    );
}

#[test]
fn meter_change_sends_only_meter() {
    // set.meter は SetMeter を送るだけで、入力済みのデータを送り直さない
    use crate::common::lpnlib::ElpsMsg::*;
    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
    cmd.put_and_get_responce("[d,r,m,f/s,l,t,d]");
    cmd.put_and_get_responce("@1=[s,l,t,d]");
    cmd.put_and_get_responce("{C/C/X@1/C}");
    cmd.put_and_get_responce("D.[____/-*-*]");
    while rxmsg.try_recv().is_ok() {}
    cmd.put_and_get_responce("set.meter(3/4)");
    let msgs: Vec<_> = std::iter::from_fn(|| rxmsg.try_recv().ok()).collect();
    assert_eq!(msgs.len(), 1, "{msgs:?}");
    assert!(matches!(msgs[0], SetMeter([3, 4])));
}

#[test]
fn data_keeps_input_meter() {
    // 入力したときの拍子で読み、あとで拍子を変えても、送り直すときはその拍子のまま
    use crate::common::lpnlib::{ElpsMsg::*, *};
    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
    let sent = |cmd: &mut crate::cmd::cmdparse::LoopianCmd, input: &str| {
        cmd.put_and_get_responce(input);
        let mut ret = None;
        while let Ok(msg) = rxmsg.try_recv() {
            if let Phr(_, dt) = msg
                && dt.vari == PhraseAs::Normal
            {
                ret = Some((dt.whole_tick, dt.auftakt, dt.msr_tick, dt.evts.len()));
            }
        }
        ret
    };
    let a4_44 = sent(&mut cmd, "[A4:d,r,m]").unwrap();
    assert_eq!((a4_44.1, a4_44.2), (4, 1920));
    // 拍子を変えても送らない
    assert_eq!(sent(&mut cmd, "set.meter(3/4)"), None);
    // オクターブを変えて送り直すときも、4/4 で読んだまま（弱起も残る）
    assert_eq!(sent(&mut cmd, "set.oct(+1)"), Some(a4_44));
    // 新しく入力したものは 3/4 で読む
    let p34 = sent(&mut cmd, "[d,r,m]").unwrap();
    assert_eq!((p34.0, p34.2), (1440, 1440));
    // 3/4 では A4 は収まらない
    assert_eq!(
        cmd.put_and_get_responce("[A4:d,r,m]").unwrap().0,
        "Auftakt beat is out of the measure!".to_string()
    );
    // ペダルも入力したときの拍子で数える
    cmd.put_and_get_responce("D.[____/-*-*]");
    let mut pedal = None;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(p, dt) = msg
            && p as usize == DAMPER_PART
        {
            pedal = Some((dt.whole_tick, dt.msr_tick));
        }
    }
    assert_eq!(pedal, Some((2880, 1440)));
}

/// 入力を一つ渡し、返答と、送られた最後のフレーズ（whole_tick, do_loop, nobar, 最後の音の dur）を返す
#[cfg(test)]
fn input_phrase(input: &str) -> (String, Option<(i16, bool, bool, i16)>) {
    use crate::common::lpnlib::ElpsMsg::*;
    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
    let reply = cmd.put_and_get_responce(input).unwrap().0;
    let mut phr = None;
    while let Ok(msg) = rxmsg.try_recv() {
        if let Phr(_, dt) = msg {
            let last_dur = dt.evts.last().map_or(0, |ev| ev.dur());
            phr = Some((dt.whole_tick, dt.do_loop, dt.nobar, last_dur));
        }
    }
    (reply, phr)
}
#[test]
fn phrase_overflow_warning() {
    const SET: &str = "Set Phrase!";
    const WARN: &str = "Set Phrase! Warning: notes overflow the measure!";
    // 最後の音が小節からはみ出す: 音は小節線で切り、長さは小節の倍数（4 章の ①）
    assert_eq!(
        input_phrase("[d,r,m,f/s,l,t,hd]"),
        (WARN.to_string(), Some((3840, true, false, 480)))
    );
    // 収まる入力は警告しない
    assert_eq!(
        input_phrase("[d,r,m,f/s,l,t,d]"),
        (SET.to_string(), Some((3840, true, false, 480)))
    );
    // 途中の小節で、入りきらずに捨てた音も警告する
    assert_eq!(
        input_phrase("[d,r,m,f,s/d]"),
        (WARN.to_string(), Some((3840, true, false, 480)))
    );
    // 小節線の前の空き（休符で補う）は、はみ出しではない
    assert_eq!(input_phrase("[d,r,m,f,/s]").0, SET);
    // 繰り返さないフレーズは対象にしない
    assert_eq!(input_phrase("L1.[d,r,m,f/s,l,t,hd//]").0, SET);
    // Violin も対象
    assert_eq!(input_phrase("V1.[d,r,m,f,s]").0, WARN);
    // variation・@msr(M)= も対象
    assert_eq!(input_phrase("@msr(2)=[d,r,m,f,s]").0, WARN);
    assert_eq!(
        input_phrase("@1=[d,r,m,f,s]").0,
        "Set Variation Phrase! Warning: notes overflow the measure!"
    );
    assert_eq!(input_phrase("@1=[d,r,m,f]").0, "Set Variation Phrase!");
}
#[test]
fn phrase_nobar() {
    // nobar(): 小節線で区切らず、音を並べた長さがフレーズの長さ。警告しない
    assert_eq!(
        input_phrase("[d,r,m,f/s].nobar()"),
        ("Set Phrase!".to_string(), Some((2400, true, true, 480)))
    );
    assert_eq!(
        input_phrase("[d,r,m,f,s].nobar()"),
        ("Set Phrase!".to_string(), Some((2400, true, true, 480)))
    );
    // 小節線を越える音も切らない
    assert_eq!(
        input_phrase("[d,r,m,hf].nobar()"),
        ("Set Phrase!".to_string(), Some((2400, true, true, 960)))
    );
    // 繰り返さないフレーズにも効く（前のフレーズが鳴り終わった直後から始まれる）
    assert_eq!(
        input_phrase("[d,r,m,f/s//].nobar()"),
        ("Set Phrase!".to_string(), Some((2400, false, true, 480)))
    );
    // 弱起とは一緒に使えない（入力を受け付けない）。繰り返さないフレーズでも同じ
    const AUFTAKT_ERR: &str = "Auftakt can't be used with nobar()!";
    assert_eq!(
        input_phrase("[A3:d,r/m,f,s].nobar()"),
        (AUFTAKT_ERR.to_string(), None)
    );
    assert_eq!(input_phrase("[A3:d,r/m,f//].nobar()").0, AUFTAKT_ERR);
    assert_eq!(input_phrase("@1=[A3:d,r/m,f,s].nobar()").0, AUFTAKT_ERR);
    // A1 は弱起ではないので使える
    assert_eq!(input_phrase("[A1:d,r,m,f,s].nobar()").0, "Set Phrase!");
    // @msr(M)= は、小節の予定に入るだけで送られない。nobar() も使える
    assert_eq!(
        input_phrase("@msr(2)=[d,r,m,f/s].nobar()"),
        ("Set Phrase!".to_string(), None)
    );
    // variation は自分に戻らず、小節頭で始まるので、nobar() は選べない
    assert_eq!(
        input_phrase("@1=[d,r,m,f/s].nobar()").0,
        "nobar() can't be used for variation!"
    );
}

/// ASCII 以外の文字は入力行に入らない（以前は 2 文字目でパニックしていた）
#[test]
fn non_ascii_input_ignored() {
    use crate::cmd::input_txt::{InputText, KeyInput};
    use nannou::prelude::KeyCode;
    let (txmsg, _rxmsg) = std::sync::mpsc::channel();
    let mut itxt = InputText::new(txmsg);
    let mut gmsg = Vec::new();
    for ch in ["a", "Œ", "Œ", "b"] {
        itxt.key_input(KeyInput::Pressed(KeyCode::KeyQ, Some(ch.into()), false), &mut gmsg);
        itxt.key_input(KeyInput::Released(KeyCode::KeyQ), &mut gmsg);
    }
    itxt.key_input(KeyInput::Pressed(KeyCode::Backspace, None, false), &mut gmsg);
    assert_eq!(itxt.get_input_text(1000.0, 10.0).0, vec!["a".to_string()]);
}

/// graph.auto / graph.ptn の番号には、(0/1) や (v/h) の引数を付けられる
#[test]
fn graph_number_with_arg() {
    use crate::graphic::generative_view::{GraphicMsg, GraphicPatternSpec};
    let (txmsg, _rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
    let spec = |name: &str, arg: Option<&str>| GraphicPatternSpec {
        name: name.to_string(),
        arg: arg.map(|x| x.to_string()),
    };
    assert_eq!(
        cmd.put_and_get_responce("graph.auto(4,1(1)-6(h)-6)").unwrap().1,
        GraphicMsg::AutoPattern {
            bar: 4,
            patterns: vec![
                spec("beatlissa", Some("1")),
                spec("noteroll", Some("h")),
                spec("noteroll", None),
            ],
        }
    );
    assert_eq!(
        cmd.put_and_get_responce("graph.ptn(6(h))").unwrap().1,
        GraphicMsg::Pattern {
            name: "noteroll".to_string(),
            arg: Some("h".to_string()),
        }
    );
}

/// graph.part(on/off) で、各パートの状況の表示を切り替える
#[test]
fn graph_part_visible() {
    use crate::graphic::generative_view::GraphicMsg;
    let (txmsg, _rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
    for (txt, msg) in [
        ("graph.part(off)", GraphicMsg::PartVisible(false)),
        ("graph.part(on)", GraphicMsg::PartVisible(true)),
        ("graph.part(x)", GraphicMsg::What),
    ] {
        assert_eq!(cmd.put_and_get_responce(txt).unwrap().1, msg);
    }
}
