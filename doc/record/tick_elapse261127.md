# elapse の時間表現を tick に一本化する

2026-11-27 に検討を始めた。ステップ 1〜3 は 2026-11-30 までに実装した。ステップ 4.1・4.2 は 2026-12-04 に、4.3・5.1・5.2 は 2026-12-07 に実装した。ステップ 6 は、拍子変更の対処（`change_meter261207.md`）のあとに回す。

## 1. 目的

1. 演奏中の位置を `msr / tick`（小節番号 + 小節内 tick）ではなく、**再生開始からの通算 tick（絶対 tick）だけ**で表す。UI に出す measure / beat はそこから換算する
2. PhrLoopManager の A/B 二つの instance ののりしろを、1 小節から **480 tick** に縮める
3. （将来）小節頭でしか loop が始まらない今の仕様をやめ、任意のタイミングで loop を始められるようにする
4. 再生中に入力したフレーズを、次の小節頭を待たず、入力した直後から追いかけ再生で鳴らす（ステップ 5）
5. play・resume してから鳴り始めるまでの待ち時間を、1 小節から 480 tick にする（ステップ 5）

## 2. 決めたこと

### 2.1 方針

- **目に見える仕様は、原則として変えない**。1〜2 は「何が鳴るか」も、画面やコンソールに出るもの（デバッグ用の `println!` を含む）も、原則として変えずに行う。前の動きが明らかにおかしいところ（rit. と拍子変更の重なり、拍子変更のあとのループのずれなど）は直し、直したものは 2.3〜2.5 と各ステップの「前と変わること」に書く。3 はその後に仕様を決めてから行う。4〜5 は仕様の変更としてステップ 5 で行う
- **MeterMap（小節の目盛り）は演奏スレッドだけが持ち、絶対 tick と小節・拍の変換は elapse の中で行う**。スレッド間では共有しない
- **小節という概念は残す**。拍子・テンポ変更、fine、rit.、composition、pedal、flow は小節・拍に結びついている。「時刻は絶対 tick、小節は絶対 tick から引く目盛り」と分ける
- **のりしろは 480 tick の定数にする**。**こうすることで、次のループの中身を決める時点が「終了 1 小節前の小節頭」から「本体の開始の 480 tick 前」に移る**。切り替えの締め切りが遅くなり、判断が小節頭から切り離される。これは**仕様ではなく非機能性能の改善**として、今回やりたいことの一つ

### 2.2 実装の前提

| # | 内容 | 決定 |
|---|---|---|
| 1 | 絶対 tick の型と、最大小節数 | 中身は `i32` の newtype（`struct AbsTick(i32)`）。小節内 tick（`i32`）と混ぜるとコンパイルエラーになる。最大小節数は 99999 とし、99999 小節目が終わったら再生を止める（4/4・120 BPM で約 55 時間）。99999 小節でも、1 小節が 21474 tick（4/4 で約 11 小節ぶん）までなら i32 に収まる。「起きない」は番兵の値（前の `FULL` = 10000 小節）ではなく、`next()` の戻り値の enum（`NextTick::Finished`）で表す（6.2） |
| 2 | 拍子変更を予約したときの、小節頭の tick | 拍子変更は入力した時点ではなく、次の小節頭で反映される（`beat_stock` に置いておき、`measure_top` で TickGen に渡す）。そのため、予約が入ると、その先の小節頭の tick が変わる（例: 4/4 の途中で 3/4 を予約すると、2 つ先の小節頭は今から 1920+1920 ではなく 1920+1440 になる）。予約も MeterMap に「次の小節頭から 3/4」として入れる。Elapse は小節頭の tick を持ち続けず、いつも MeterMap に聞く。こうすると、Elapse 側は予約を意識しなくてよい。予約は「次の小節頭より後」にしか効かないので、Part が覚えている次の小節頭は予約で変わらない。小節頭以外の予定（音を止める時点など）は、予定を立てたときの MeterMap で決まる（ステップ 2 の「前と変わること」） |
| 3 | 移行のしかた | 先に名前だけを変える（`CrntMsrTick` → `CrntTick`、フィールドの `tick` → `tick_in_msr`）。名前の置き換えは、漏れがあればコンパイラが見つける。そのあとで `tick: AbsTick` を足し、少しずつ置き換える。名前を変えずに `tick` の意味だけを変えると、使う側の間違いをコンパイラが見つけられないので、その順にはしない |
| 4 | composition を tick 化したとき、拍子変更で和音の位置を「拍番号」で保つか「tick」で保つか | 今と同じ（拍番号で保つ）。今の `reunfold` の動きを確認して合わせる |
| 5 | ループの周期と、のりしろの持ち方 | 今は `add_float_part` がのりしろを `whole_tick` に足し、instance 側で小節数に割り戻して（`max_loop_msr`）次の instance を作る小節を決めている。のりしろを 480 にすると割り切れなくなる。**データは今と同じく、のりしろを tick 0 から置き、イベントをのりしろの分だけ後ろにずらす**（前にずれる音もデータ内で 0 以上に収まり、`clamp(0, whole_tick)` などの今の処理がそのまま使える）。周期は `whole_tick` からのりしろを引いて出し、次の instance の開始は「今の instance の開始 + 周期」とする。小節数への換算はしない |

### 2.3 仕様の変更: swing は x/4 のときだけ効く

今の swing は、拍子によらず 480 tick（4 分音符）ごとに裏の 8 分音符を遅らせる。x/8・x/2 では拍と単位がずれ、5/8・7/8 のように 1 小節が 480 で割り切れない拍子では、小節の終わりで譜面上の位置が次の小節頭へ跳ぶ。

- swing（`set.elasticity(2, depth)`）は、1 拍が 480 tick の拍子（x/4）のときだけ効く。それ以外の拍子では揺れなしとして扱う
- 設定（type・depth）は持ち続ける。演奏中に拍子が x/4 以外になればその小節頭から swing が止まり、x/4 に戻れば再び効く
- ステップ 1-3 で実装した

マニュアルの修正候補（まだ直していない）:

- `doc/manual.md` の `set.elasticity(type, depth)`（597 行付近）: type の説明に「Swing は x/4 拍子のときだけ効く。それ以外の拍子では自動で無効になり、x/4 に戻ると再び効く」を足す
- `doc/manual_en.md` の `set.elasticity(type, depth)`（562 行付近）: 同じ内容を英語で足す

### 2.4 仕様の変更: rit. と拍子変更を重ねない

前は、rit. 中に拍子が変わると、rit. がいったん止まってから準備したときの拍子のまま始め直され、小節番号と小節内 tick が食い違っていた。

- rit. の途中（準備中を含む）の小節頭から拍子を変えようとすると、変更は rit. が終わる小節頭まで延期する
- 拍子変更の予約があるときに、それをまたぐ rit. が入力されたときも、rit. は指定どおりの小節数で行い、拍子変更を rit. が終わる小節頭まで延期する。入力の順番によらず、拍子は rit. が終わった小節から変わる
- rit. が終わる小節頭から拍子が変わるのはよい。rit. はその小節頭で必ず終わる
- 拍子変更は fermata を解かない。fermata 中に来た変更は、止めて再生し直したときに反映する（rit. のあとの fermata も、`fermata` 単独も同じ）
- 反映される前に止めた拍子変更は、次に再生を始めたときに反映する。resume でも、再開した小節から新しい拍子になる（前は、再開した小節は元の拍子で、次の小節頭で反映していた）
- rit. が拍子変更の小節頭から始まる場合（1 小節の最後の拍で rit. を入力したとき）は、変更をまたがないので、新しい拍子で rit. する
- 止めたとき（stop・fine・最大小節数）は、準備中・途中の rit. と fine の予約をすべてクリアする。前は残っていて、再生し直すとすぐに rit. が始まったり、最初の小節頭で fine したりした
- ステップ 1 で実装した。延期したときはコンソールに表示する

マニュアルの修正候補（まだ直していない）:

- `doc/manual.md` の `set.meter(4/4)`（184 行付近）・`rit.`（552 行付近）: 「rit. の途中では拍子は変わらない。rit. 中に `set.meter` を入力すると、rit. が終わる小節から変わる」「拍子変更を予約した直後に `rit.bar(N)` を入力したときも、拍子は rit. が終わる小節から変わる」「fermata 中に `set.meter` を入力すると、止めて再生し直したときに反映される」「拍子が変わる前に止めると、次に再生を始めた（再開した）小節から新しい拍子になる」を足す
- `doc/manual_en.md` の `set.meter(4/4)`（174 行付近）・`rit.`（517 行付近）: 同じ内容を英語で足す

### 2.5 仕様の変更: rit. の続きを予約する

前は、rit. の途中で rit. を入力すると、今の rit. がその場で打ち切られ、tick が rit. を始めた小節の頭に戻っていた。拍子を変えながら rit. を続けたいときは、cmd が rit. を分けて送れるよう、elapse で続きを受け付ける。

- rit. 中・fermata 中に入力した rit. は、続きとして予約する。予約は一つだけで、後から入力した方で置き換える（それ以上つなぐのは cmd で行う）
- 準備中（まだ始まっていない）rit. に入力した rit. は、今までどおり置き換える。準備中の `rit.fine` を fine なしの rit. で置き換えたときは、fine も取り消す（前は fine が残り、置き換えた rit. の途中で止まることがあった）
- 続きの rit. は、今の rit. が終わる小節の頭から、そこで到達したテンポで始める。その小節頭から拍子が変わるときは、新しい拍子で行う
- 今の rit. が fermata で終わるときは、続きを fermata の間持っておき、resume した小節の頭から始める。`fermata` 単独の間に入力した rit. も同じ
- fermata 中の `resume` は、cmd が再生中と見て送っていなかった（「Playing now!」）。cmd は再生中でも送り、fermata 中かどうかは elapse が判断するようにした。fermata 中でない再生中の `resume` は elapse が無視する
- fine に向かっている rit. の途中に入力した rit. は捨てる
- 止めたとき（stop・fine・最大小節数）は、続きの予約もクリアする
- `rit.fine` で止まる位置は、rit. が終わる小節の頭にした。前は入力した小節から数えていたため、最後の拍で入力して rit. が次の小節から始まると、rit. が終わる 1 小節前で止まっていた。続きの rit. に fine を付けたときは、続きの rit. が終わる小節の頭で止まる
- 予約したとき・捨てたときはコンソールに表示する

マニュアルの修正候補（まだ直していない）:

- `doc/manual.md` の `rit.`（552 行付近）: 「rit. の途中や fermata 中に rit. を入力すると、今の rit. が終わった小節から、そのテンポのまま続けて rit. する（予約は一つ。後から入力した方が残る）。fermata のあとは、再開した小節から始まる」「`rit.fine` の途中に入力した rit. は無視される」「始まる前の `rit.fine` を fine なしの rit. で入力し直すと、fine も取り消される」を足す
- `doc/manual_en.md` の `rit.`（517 行付近）: 同じ内容を英語で足す

## 3. やること（実装の順番）

途中のステップで全体が正しく動く必要はない。途中の状態を正しく動かすためだけの実装はしない。確認は、動く状態になった区切りで、`cargo test` と、模擬時計（または実時間）で ElapseStack を動かして Note On / Off の並びを前のコミットと比べる一時的なテストで行う。IAC Driver での間隔の実測は行わない。ステップ 1〜2 は原則として振る舞いを変えないので、同じ入力で Note On の並びが変わらないことを確かめられる。ステップ 3 も仕様は変えないが、次のループの中身を決める時点が変わる（2.1）

### ステップ 1: MeterMap を作り、TickGen が絶対 tick を出す

詳細: 6.2, 6.3

1. 名前を変える（2.2-3）。振る舞いは変わらない
2. `MeterMap` を作る（2.2-2 の拍子変更の予約も含める）
3. `TickGen` が絶対 tick を出すようにし、`CrntTick` に `tick: AbsTick` を足す
4. 99999 小節目が終わったら再生を止める（2.2-1）
5. 単体テスト: `gen_tick()` は `Instant` を引数に取るので、合成した時刻で決定的にテストできる。今の TickGen と同じ (msr, tick) が出ることを、拍子変更・テンポ変更・rit.・fermata・elastic を含めて確認する

2026-11-28〜29 に実装した。

- `AbsTick` と `MeterMap` は `elapse/meter_map.rs`。最大小節数は `MAX_MEASURE`（`common/lpnlib.rs`）
- rit. は、前と同じく rit. を始めた小節の頭からの積算 tick を RitGen が出し、`base_tick` に足して絶対 tick にする。rit. の間は拍子が変わらない（2.4）ので、RitGen の中は 1 つの拍子の `tick_for_onemsr` で計算してよい
- テスト: `test/tickgen_ref.rs` に前の TickGen（2b1e76f）を写し、`test/test_tickgen.rs` で同じ操作に対して同じ (msr, tick) が出ること、絶対 tick が「小節頭 + 小節内 tick」であることを確かめた。2.3〜2.5 で仕様を変えたところは、新しい動きを確かめるテストにした。`test/test_meter_map.rs` は MeterMap の換算と予約

### ステップ 2: Elapse を絶対 tick に

詳細: 6.2

1. `Elapse::next()` を `(NextTick, bool)` にする。`timing_condition` を tick 比較にする
2. `pick_up_first` / `next_wait` を優先度つきキュー（tick, 優先度）にする。今は 1 イベント処理するたびに全 Elapse を走査している（Note も Elapse なので、和音が多いほど遅い）。比較キーが整数 1 つになるこのステップで行うのが一番手間が少ない
3. Note / Pedal / Flow / BrokenPattern / ClusterPattern / FloatingTick の小節繰り上げ・繰り下げの処理を消す
4. 小節頭で起きる Elapse は `next()` で `meter_map.next_msr_top(now)` を返す

影響範囲が一番広い（全 Elapse の `next()` と `process()`）が、変更自体は機械的。

2026-11-29 に実装した。

- 優先度つきキューは `elapse/elapse_queue.rs` の `ElapseQueue`。キーは (絶対 tick, 優先度, seq)。seq は `elapse_vec` に入れた順の番号で、前の「同じ時点・同じ優先度なら `elapse_vec` の順」をそのまま保つ。`Max Debcnt` と `elapse_vec.len()` の意味は変わらない
- fermata 中は floating な Elapse（Note）だけが `imaginary_tick` まで進むので、floating とそれ以外でキューを分け、両方の先頭のうち処理すべきものの小さいほうを取り出す
- 取り出すときに先頭を今の `next()` と照らし、消えたもの・`Finished` は捨て、遅くなったものは入れ直す。早まったものはこれでは見つけられない。早まるのは message（phrase、sync、拍子、start / clear など）と MIDI 受信のときだけなので、そのあとで全 Elapse を入れ直す
- `imaginary_tick` は `Option<AbsTick>`（fermata の小節頭 + 経過）にし、次の小節頭の 1 tick 前で止める。前は「同じ小節の中だけ比べる」ことで、fermata 中に次の小節以降のイベントが起きなかったので、それを保つ
- Loop の内部（`calc_serial_tick` / `gen_msr_tick` / `first_msr_num` など、小節で数える部分）はステップ 3 で直す。ステップ 2 では、そこで出した (小節, 小節内 tick) を `msr_top(小節) + 小節内 tick` で絶対 tick にして Elapse に渡す
- TickGen の小節内 tick を、小節の長さ未満に収めた。小節番号は経過 tick の切り捨てで決まるが、小節内 tick は四捨五入（と elastic）で出すので、小節の終わりで小節の長さ（4/4 なら 1920）に届くことがあった。前は (小節, 小節内 tick) で比べていたので、届いても次の小節の予定は起きなかった。絶対 tick で比べると次の小節頭に届き、Part が前の小節番号のまま小節頭の処理をして、次のループの instance を作る時点がずれた（ループの 2 回目以降で冒頭の音がすぐ切れる、2 回目が鳴らない、など）。`test_tickgen.rs` に、小節内 tick が小節の長さ未満であることの確認を足した
- テスト: `test/test_elapse_queue.rs` で、ランダムな操作（追加、process 後の入れ直し、外から遅らせる・消す、message のあとの入れ直し、fermata）に対して、前の全走査と同じ順に取り出すことを確かめた

前と変わること（鳴る音は変わらない見込み）:

- 予定の絶対 tick は、予定を立てたときの MeterMap で決まる。拍子変更の予約がその予定より前に入ると、前の (小節, 小節内 tick) で持っていたときとは位置がずれる。たとえば、2 小節以上先で音を止める予定（長い音）が、新しい拍子の小節に入る場合。前は今の小節の長さで繰り上げていたので、新しい拍子では長さが変わっていた。今は tick 数（長さ）が保たれる。ループの音は、拍子を変えると sync で作り直されるので、ほぼ影響しない
- 消えた Elapse（`destroy_me()` が true）は、キューから取り出さない。前は時点が来ると選んでいたが、その `process()` は何もしなかった
- Flow の最初の小節頭の処理が、1 小節目ではなく再生を始めた小節から起きる（終わった音を `note_stock` から外すだけで、音は変わらない）
- 小節内 tick が小節の長さに届いたとき、前はありえない拍（4/4 の 5 拍目）の拍頭（`UiMsg::NewBeat(4)`、Flow の和音の MIDI 出力）と、その拍の表示を出していた。今は出ない

確認: 一時的なテストで ElapseStack を実時間で 20 秒動かし（8 音のフレーズ + composition、`verbose` の表示）、Note On / Off の並びが直前のコミット（f39e7ca）と同じであることを確かめた。IAC Driver での間隔の実測は、準備が大がかりなので行っていない

### ステップ 3: ループの内部を tick にし、のりしろを 480 tick にする

詳細: 6.4

のりしろを 1 小節のまま tick にしてから 480 にすると、同じところを 2 回書き直すことになるので、一度に行う。

1. `PhrLoopWrapper` / `PhraseLoop` の原点を `origin: AbsTick` にし、`LoopPhase` を tick で判定する
2. 前ののりしろを 480 tick、後ろののりしろを 0 にする（古い instance は本体の終わりで自分を消す）。アウフタクトも 6.4 の式で扱い、`add_float_part` の分岐をなくす
3. 次の instance を始める時点を「今の instance の開始 + 周期（`whole_tick` − のりしろ）」で決める。`max_loop_msr` / `end_cnct` の小節数への換算をなくす（2.2-5）
4. `Part::next()` が「次の小節頭」と「次の instance 開始点」の早いほうを返すようにし、phrase の判断は instance 開始点、composition の処理は小節頭、と分ける
5. 追いかけ再生（`chasing_play` / `set_forward`）を経過 tick で行う
6. `CompositionMap` を、ループ内 tick の昇順の配列 + 二分探索で引く形にする（2.2-4 のとおり拍番号の扱いは今と同じ）
7. variation の先読み、`PhraseAs::Measure(n)`、再生開始直後の扱いを tick で書き直す（4 章）
8. マニュアルに書かれている切り替えの締め切りの説明があれば見直す

ロジックが一番込み入っている（`PhrLoopManager::msrtop` の分岐、追いかけ再生、variation の先読み）。

2026-11-29 に実装した。

- `PhrLoopWrapper` は `origin`（データの tick 0）、`body_start`（本体の開始。小節頭）、`body_end`（本体の終わり = `body_start` + 周期）を絶対 tick で持つ。`LoopPhase` と `begin_phr` / `end_cnct` / `max_loop_msr` はなくした。表示用の「何小節目 / 全何小節」だけは、作ったときに `body_msr` と `loop_msrs` を出しておく
- のりしろは `LOOP_MARGIN`（480）。`PhrStock::with_margin` が、アウフタクトなしはイベントを 480 後ろにずらし、アウフタクトは 6.4 の式で弱起の前の休符を読み飛ばす（`lead` = 480 + 弱起の長さ）。周期は `whole_tick - lead`。弱起の長さは、予約を含めた最後の拍子の 1 小節で出す（cmd は予約した拍子で変換して送ってくるため）
- 次のループを決める時点は「最後に作った instance の `body_end` − `phr_stock[0].lead`」。次のループは必ず Normal（`phr_stock[0]`）から作るので、その lead を使う。決めたら `decided` を立てる（繰り返さないときも、二度決めないため）
- 小節指定・variation は、小節頭で次の小節頭から始まるものを `reserved_start`（本体の開始, Phrase）として予約し、「本体の開始 − その Phrase の lead」で作る。先読みは今と同じ 1 小節
- `Part::next()` は「次の小節頭」と `PhrLoopManager::next_decision()` の早いほう。小節頭では composition・variation の確認・予約・追いかけ再生・key 変更、判断の時点では instance の生成（`PhrLoopManager::decide`）と分けた
- `del_a_ev` / `del_b_ev` はなくした。instance を作るとき、同じ時点かそれより後から本体を始める instance は置き換え（`set_destroy`）、それより前からの instance は新しい本体の開始で `PhraseLoop::cut_at` により終わらせる（記譜上の tick がそこに達したら、イベントを鳴らさずに終わる）。後ろののりしろはないので、ループの終わりでは自然に終わる。`phrase = []` のときだけ、次の小節頭で両方を消す（`del_at`）
- 追いかけ再生は、今のループの `body_start` にそろえて作り、`set_forward(今 − origin)` で経過 tick まで読み飛ばす。今のループの最後の小節で追いかけたときは、新しい instance の `body_end` を今のループの終わりにし、そこで新しい Phrase の頭に戻す（前と同じ）
- `PhraseLoop` は `Loop` trait をやめ、`origin: AbsTick` から直接計算する。broken / cluster パターンの小節は、イベントの絶対 tick を MeterMap で小節に換算して出す。`Loop` trait は PedalLoop だけが使う
- `CompositionMap` は、和音を拍ごとの表（`[msr][beat]`）から、和音が変わる拍とイベントのある拍だけの、ループ内の (小節, 拍) の昇順の配列にし、二分探索で引く。位置は拍番号のままなので、`reunfold` の動き（増えた拍は小節の最後の拍を写す、減った拍は捨てる）は今と同じ。`damper_map` は値が入ることがなかった（`last_pedal` が常に None）ので消した

マニュアルの修正候補（まだ直していない）:

- `doc/manual.md` の弱起の **<注意!>**（277 行付近）: 締め切りが「最後の小節の頭」から「弱起の部分が鳴り始める前」になったので、「弱起のフレーズの次に再生するフレーズは、最後の小節で弱起の部分が鳴り始めてから入力すると、弱起の部分が途中まで鳴ってしまう。従って、弱起の部分が鳴り始める前に入力するか、弱起のフレーズに `//` を入れ、繰り返さないようにするなど注意が必要である」に直す
- `doc/manual_en.md` の弱起の **<Note!>**（259 行付近）: 同じ内容を英語で直す

前と変わること:

- 拍子変更のあとのループが、新しい拍子の小節頭からずれずに始まる。前は、送り直されたフレーズに前の拍子の 1 小節ぶんののりしろを足していたため、4/4 → 3/4 で 1 拍遅れて始まり、最初の音が鳴らなかった（4 章の「拍子変更時のループ」）。今はのりしろが拍子によらない
- 次のループの instance を作る時点が、ループの最後の小節頭から、次の本体の開始の lead 前（アウフタクトなしは 480 tick 前）になった。それより前に入力したフレーズは、次のループから鳴る
- 弱起のフレーズにも前ののりしろ（480）ができ、弱起の頭の装飾音符などが鳴る場所ができた
- composition の `@n` を参照したときに、その variation がまだ届いていなければ、予約を持ち越さない。前は予約が残り、あとで variation が届いた次の小節頭で突然始まった
- 同じ tick に複数のパートの音があるとき、MIDI の送り順が変わることがある（instance を作る順が変わるため）

確認:

- `test/test_cmps_map.rs`: 前の拍ごとの表の作り方を残し、ランダムな和音の並びと拍の数の変更に対して、`scan_chord` と `gen_damper_ev_map` が同じ結果を返すことを確かめた
- 一時的なテストで、時刻を 1ms ずつ進めて ElapseStack を動かし（散らしなし）、直前のコミット（ab9ea90）と Note On / Off を比べた。ループ、差し替え（長い・短い、ループの途中・最後から 2 小節目・最後の小節）、アウフタクト（A2, A3, variation）、variation と小節指定、装飾音符とアルペジオ、2 パートと `sync.left` は、同じ tick の中の順を除いて同じ。`sync`・`set.meter(3/4)`・stop / resume・`[]` を含む場合は、拍子変更のあとだけ上のとおり変わった
- IAC Driver での間隔の実測はしていない

残っていること:

- 弱起の長さ + 480 が 1 小節より長いとき（`A1:`）、variation・小節指定の先読みが 1 小節なので、判断が遅れ、過ぎた分の弱起の音がまとめて鳴る → ステップ 4.2 で、`A1:` は弱起なしとして扱い、小節に収まらない `An:` は入力エラーにした。lead は 1 小節以下になる
- 4 章の「resume の直後」の確認 → ステップ 5.2 で確かめた。resume した小節の頭からフレーズの頭が鳴り、composition もその小節から頭に戻るようにした

### ステップ 4: 残りの修正（swing、弱起の拍、Pedal）

実装した。

#### 4.1 swing で小節頭の直後に tick が戻るのを直す

`swing_tick` は `raw_tick_inmsr - 1.0` で拍の頭を前の拍に含めるので、小節頭の直後（`raw_tick_inmsr` が 1 未満）で小節内 tick が −1 になることがある（`rate` が 1.5 未満、つまり depth が小さいとき）。`gen_tick` は小節内 tick の上だけを小節の長さ未満に収めていて、下は収めていないので、絶対 tick が前の小節に 1 tick 戻り、小節番号と食い違う（コードを読んで見つけた。動かしての確認はしていない）。

- 小節内 tick を 0 以上にも収める（`0..len`）。小節頭の直後は 0 のままになり、そこから増える
- 拍の途中の拍頭では、−1 は前の拍の終わりに入るだけなので、単調性は変わらない
- 確認: `test_tickgen.rs` に、swing の depth を小さくして小節頭の直後を合成時刻で通し、小節内 tick が 0 以上で、絶対 tick が単調に増えることの確認を足す

2026-12-04 に実装した。

- `gen_tick` で、小節内 tick を `min(len - 1)` から `clamp(0, len - 1)` にした
- テスト: `test_tickgen.rs` の `swing_keeps_tick_monotonic_at_msr_top`。swing の depth 1・3・5 で、50µs ごとに 10 秒（5 小節）通す。直す前は depth 1 で、再生開始の直後に小節内 tick が −1 になって失敗することを確かめた

前と変わること:

- swing の depth が小さいとき、小節頭の直後の 1 tick 足らずの間、絶対 tick が前の小節に戻らなくなった。鳴る音は変わらない見込み（戻った tick に予定のある Elapse はすでに処理済み）

#### 4.2 弱起は、小節の中から始まるものだけを指定できるようにする

`A1:` は 1 拍目から始まる「弱起」で、1 小節まるごとが弱起になり、意味をなさない。前は cmd が `A1:` をそのまま `auftakt = 1` として送り、elapse は lead を 480 + 1 小節にしていた。ステップ 3 の「残っていること」の、lead が 1 小節を超えて判断が遅れる問題は、これでしか起きない。

- cmd（`txt2seq_phr.rs` `divide_atrb`）で、`A0:`・`A1:` は弱起の属性を付けずに送る（弱起なしのフレーズと同じ）
- 弱起の開始 `(n − 1) × 480` が、入力したときの拍子の 1 小節の tick 数以上になる `An:` は、入力エラー（`Auftakt beat is out of the measure!`）にして、その入力を受け付けない。前のフレーズはそのまま残る。休符は 4 分音符なので、4/4 なら `A2:`〜`A4:`、3/4・6/8 なら `A2:`〜`A3:`、3/8 なら `A2:` だけ
- これで lead（480 + 弱起の長さ）は 1 小節以下になる。lead がちょうど 1 小節（4/4 の `A2:` など）のときは、variation・小節指定の予約と instance の生成が同じ小節頭になる

2026-12-04 に実装した。

- 判定は `PhraseComplemented::auftakt_fits`。入力のときは、格納する前に `SeqDataStock::check_auftakt` で確かめ、収まらなければ `PhraseCmdError::InvalidAuftakt` を返す（フレーズの入力と `@n=[...]`）
- 弱起の前の休符は先頭の音符として入っていて、`rpt()` で繰り返されたり、後ろの音符が音価を受け継いだりするので、あとから取り除くことはしない。弱起のある入力は、格納するときに `An:` を書かなかったものとしての補完結果（`complement_phrase_ignoring_auftakt`）も `PhraseDataStock::cmpl_no_auftakt` に持っておき、変換するとき（`set_recombined`）に、その拍子で弱起が収まらなければそちらを使う。送る弱起の拍は、変換に使った補完結果から出す
- lead がちょうど 1 小節のとき: `Part::process` は小節頭で予約（`PhrLoopManager::msrtop`）をしてから、同じ `process` の中で `decide` を呼ぶので、予約のあとに生成される（コードで確かめた）
- テスト: `test_general.rs` の `auftakt_within_measure`（拍子ごとに受け付ける・受け付けない `An:`）、`auftakt_a1_is_same_as_plain`（`A0:`・`A1:` は弱起なしと同じデータになる）、`rejected_auftakt_keeps_previous_phrase`（エラーのとき何も送らず、前のフレーズが残る。`@n=` もエラーになる）、`auftakt_out_of_measure_after_meter_change`（4/4 の `A4:` を 3/4 にすると、3/4 で `[d,r,m]` と入れたのと同じものを送り、4/4 に戻すと元の弱起で送る）

前と変わること:

- `A1:` のフレーズが、最初の 1 小節を前のループに重ねず、普通のフレーズとして鳴る
- 小節に収まらない `An:` は、前はそのまま受け付けていた。今はエラーになり、鳴っているフレーズは変わらない

- 受け付けたあとで拍子を変えると、弱起が新しい拍子の 1 小節に収まらなくなることがある（4/4 の `A4:` のあとに 3/4 にするなど）。拍子を変えると cmd は全フレーズを変換し直して送るので、そのとき収まらなければ、`An:` を書かなかったものとして送る。拍子を戻せば、また弱起として送る。`@n=[...]` を、拍子を変えたあとで `{X@n}` から参照したときも同じ

#### 4.3 PedalLoop を絶対 tick にする

PedalLoop だけが、小節で数える `Loop` trait（`calc_serial_tick` / `gen_msr_tick`、`first_msr_num`）を使っている。PhraseLoop と同じく `origin: AbsTick` から計算する形にし、`Loop` trait をなくす。

- 経過は `crnt.tick − origin`、次のイベントは `origin + t`。`evt_msr` などの小節番号は、要るところだけ MeterMap で出す
- `restart`（start で `first_msr_num` を置き直す）は、start で `origin` を置き直す形にする
- 確認: 模擬時計で、damper の On / Off の並びが前のコミットと同じであることを確かめる（拍子変更をまたぐ場合は、ステップ 2 の「前と変わること」と同じく tick 数が保たれる）

2026-12-07 に実装した。

- `PedalLoop` は `origin`（ループを始めた小節の頭の絶対 tick）を持ち、経過は `crnt.tick − origin`、次の予定は `origin + フレーズ内の位置`、Damper を鳴らす時点は `origin + 拍の頭の位置 + 拍の中のずらし（30 / 拍 − 30）` で出す。`first_msr_num` / `evt_msr` と `Loop` trait（`elapse_base.rs`）はなくした
- フレーズ内の位置は、ループを始めたときの 1 小節と 1 拍の tick 数で数える。前は、1 拍はループを始めたときの値、1 小節はそのときの拍子の値を使っていた
- `restart` は、start のあとの最初の process で `origin` をその小節の頭に置き直す

前と変わること:

- ループの最初の damper イベントが、本来の位置で鳴る。前は最初のイベントの小節を 0 小節目として扱っていた（`evt_msr` / 前の `next_msr` の初期値が 0）ため、時点が過去になり、ループを作った小節頭ですぐ鳴っていた。拍の頭のイベントでは 30 tick 早いだけだが、頭が拍の途中や後ろ寄りのイベントでは、そのぶん早く鳴っていた。ループは周期ごとに作り直すので、各周期の頭で起きていた。play・resume の直後は start で小節を置き直していたので、正しかった
- 拍子変更をまたぐループの位置が、tick 数で保たれる。前は、イベントの小節を「そのときの 1 小節の長さ」で数え直していたため、拍子変更のあとで位置が詰まり、同じ時点に重なることがあった。また、イベントの拍がその小節の拍数以上のとき（3/4 なのに 4 拍目のデータなど）、小節を 2 回数えて 1 小節遅れて鳴っていた

確認:

- 一時的なテストで、時刻を 1ms ずつ進めて ElapseStack を動かし、直前のコミット（0768ee7）と damper（CC#64）の出力を比べた。Damper のフレーズのループ（2 小節、ハーフ、`,` `;`、`!/`、拍の途中から始まるもの）、再生中のフレーズの差し替え、`sync`・`D.sync`、stop / resume、`//`（繰り返しなし）は、各ループの最初のイベントの時点（上のとおり、小節頭 → 小節頭 + 30）を除いて同じ。`set.meter(3/4)` をまたぐ場合は、上のとおり変わった

残っていること:

- 拍子を変えたときのペダルの問題（前の拍子のデータのまま鳴る、二つのループが重なる）は、鍵盤などの同じ種類の問題とあわせて `change_meter261207.md` にまとめた。ステップ 5 のあとで対処する

### ステップ 5: 仕様の変更（追いかけ再生、再生開始）

5.1・5.2 は実装した。ステップ 3 で tick にしたことを使い、小節単位で管理していたために残っていた待ち時間を短くする。

#### 5.1 追いかけ再生を、入力した直後から行う

新しいフレーズを、入力（return）した直後から鳴らす（1 章の 4）。今は、入力した次の小節頭で追いかけ再生している。これは小節単位で管理していたときの名残りで、ステップ 3 のあとは、instance は絶対 tick で動き、`set_forward` は経過 tick で、古い instance の置き換え・`cut_at` はどの tick でもできるので、小節頭を待つ理由はない。

決めたこと:

- 追いかけ再生は、Normal のフレーズを受け取ったその時点（以下 `now`）で行う。次の拍頭などへの量子化はしない
- 追いかけるのは、今と同じく、今のループの本体の途中で、新しいフレーズの周期が今のループの周期以上のときだけ。短いときは追いかけず、今と同じく次のループの頭から切り替える
- 鳴っている音・鳴り始めた音には対処しない。古い instance が `now` より前に出した音（伸びている音、アルペジオで前に出た音、broken / cluster パターンのその小節の残り）はそのまま鳴る。新しいフレーズの、`now` より前から始まる音は鳴らさない

動き:

1. `append_phrase` で、`body_start <= now < body_end` で周期が同じか長いとき、その場で `chasing_play` を呼ぶ。新しい instance は今のループの `body_start` にそろえて作り、`set_forward(now − origin)` で `now` より前のイベントを読み飛ばす。古い instance は `gen_instance` の置き換えで `now` に消える
2. 今のループの最後の小節で追いかけたときは、今と同じく、新しい instance の `body_end` を今のループの終わりにし、そこで新しいフレーズの頭に戻る
3. 次のループの決定点（`body_end` − lead）を過ぎてからの入力は追いかけない。今と同じく、次のループの instance を新しいフレーズで作り直し、`body_end`（次の小節頭）から新しいフレーズを頭から鳴らす
4. 本体の開始前（のりしろの間）に入力したときは、今と同じく、同じ `body_start` で作り直す
5. `NewPhraseEvent::WithChasing` と、`msrtop` での追いかけ再生をなくす。`new_phrase` は、短いフレーズを次のループで切り替える予約だけになる

確認: 一時的なテスト（ステップ 3 と同じ模擬時計）で、ループの途中・最後の小節・のりしろの間の入力について、古いフレーズの音が `now` で止まり、新しいフレーズの `now` 以降の音が鳴ることを確かめる。決定点のあとと短いフレーズの入力は、ステップ 3 と同じ出力になることを確かめる

2026-12-07 に実装した。

- `append_phrase` で、本体の途中（`body_start <= now < body_end`、次のループを決める前）で周期が同じか長いときは、その場で `chasing_play(now)` を呼ぶ。短いときは `new_phrase` を立て、次のループの判断で切り替える
- `now` は直前の periodic で処理した時点で、そこまでのイベントは古い instance が出している。新しい instance は `set_forward(now − origin + 1)` で、`now` より後のイベントから鳴らす（同じ時点のイベントが二重に出ない）
- `NewPhraseEvent` をなくし、`new_phrase` は bool にした。`msrtop` の追いかけ再生をなくした

前と変わること:

- 追いかけ再生が、入力した次の小節頭からではなく、入力した直後から行われる
- 「今のループの最後の小節で追いかけたか」は、入力した時点で決まる。前は、最後の小節の 1 つ前の小節で入力すると、追いかけるのが最後の小節の頭になり、今のループの終わりで新しいフレーズの頭に戻っていた。今は最後の小節の前で追いかけるので、新しいフレーズの続きを鳴らす。また、前は最後の小節の途中で入力すると、追いかけずに次のループから切り替えていた（次の小節頭の追いかけ再生より、次のループの判断が先に来るため）。今は計画の 2 のとおり、最後の小節の残りも新しいフレーズで鳴る
- 次の小節頭から variation・小節指定のフレーズが始まる予約があっても、追いかけ再生をする（前は、その小節頭では追いかけなかった）。予約したフレーズは、予約した小節頭から始まり、追いかけた instance はそこで終わる（コードから。動かしての確認はしていない）

確認:

- 一時的なテストで、時刻を 1ms ずつ進めて ElapseStack を動かし（散らしなし）、変更前（作業ツリーの `phr_loop_mng.rs` を 0768ee7 に戻したもの）と Note On / Off を比べた。テンポは既定の 100 BPM
- ループの途中（1 小節目の途中、拍頭の直前・直後）、長い音のあるフレーズ、長いフレーズ、2 パートのうち 1 パートだけの入力: 入力の直後から新しいフレーズの続きが鳴り、古いフレーズの鳴っている音はそのまま止まる（Note Off は前と同じ時点）。古いフレーズの音が出た直後に入力しても、同じ時点の音は二重に出ない
- 最後の小節の途中の入力: 最後の小節の残りが新しいフレーズで鳴り、次のループで新しいフレーズの頭に戻る
- のりしろの間・次のループを決めたあとの入力、短いフレーズの入力、variation を使う composition: 前と同じ
- IAC Driver での間隔の実測はしていない

マニュアルの修正候補（まだ直していない）:

- `doc/manual.md` の Phrase の説明（201 行付近）: 「再生中に、今のフレーズと同じかそれより長いフレーズを入力すると、入力した直後から、新しいフレーズのループ内の同じ位置に切り替わる。すでに鳴っている音はそのまま鳴る。短いフレーズは、今のループが終わってから切り替わる」を足す
- `doc/manual_en.md` の Phrase の説明: 同じ内容を英語で足す

#### 5.2 play・resume してから鳴り始めるまでを 480 tick にする

今は、play すると 0 小節目がまるごとのりしろになって何も鳴らず、フレーズは 1 小節目の頭から鳴る（4/4 なら 1920 tick 待つ）。resume も同じ手順を通るので、再開した小節 M がまるごと鳴らず、フレーズは M+1 から鳴る（4 章の「resume の直後」）。instance を A/B の交互にしたときからこうなっている。ステップ 3 でのりしろは 480 tick になったが、時刻は鳴らし始める小節の 1 小節前の頭から進むので、待つ時間は 1 小節のまま。

以下、フレーズを鳴らし始める小節を S とする。play は S = 1、resume は S = M（M = 0 で resume したときは play と同じく S = 1）。

決めたこと:

- フレーズは S の頭から鳴る。play は今と同じ。resume は今より 1 小節早く、再開した小節 M の頭からフレーズの頭が鳴る（マニュアルの「その小節の先頭から再生を再開する」に合う）。ループの続きからではなくフレーズの頭から鳴るのは今と同じ
- 時刻を「S の頭 − 開始ののりしろ」から進める。S の前の小節は、終わりの開始ののりしろの分だけになる
- 開始ののりしろは、全パートの lead の最大（アウフタクトなしは 480、`An:` は 480 + 弱起の長さ）。フレーズのないパートは 480 とみなす。ステップ 4.2 で弱起の拍を制限するので、lead は 1 小節を超えない
- resume は、止めた位置より前に時刻が戻る。音が 1 拍遅れて鳴りだすのはよい
- UI には、戻った小節・拍を見せない。開始ののりしろの間は、鳴り始めの位置（S の 1 拍目）のまま止めておく（play でも同じにする）。のりしろの間であることを表示するかは、実装して動きを確かめてから決める

動き:

1. `ElapseStack::start` で、全パートの lead の最大から開始ののりしろを出す。今ある `first_beat`（全パートの弱起の拍を集めているが、使われていない）を、これに置き換える
2. `TickGen::start` は、`base_tick` を「S の頭 − 開始ののりしろ」にする。小節番号は S − 1、小節内 tick が途中から始まる
3. 各 Elapse の `start(at)` の `at` を、この開始の tick にする。Part は、start 直後の処理（composition の前倒し、variation の確認、instance の生成）を S − 1 小節目の途中で行い、本体は S の頭から始める（`begin_phr_ev` のまま）
4. `CmpsLoopMediator::msrtop` の start 直後の分岐は、小節番号（`crnt_.msr == 0` / `== 1`）で決めているので、S からの相対で決めるように直す
5. 鳴らし始める小節の頭で起きていた処理（`measure_top` での拍子・テンポの反映、Pedal・Flow の最初の処理）が、S − 1 小節目の途中から始めても抜けたり二重に起きたりしないようにする
6. 開始ののりしろの間は、`TickUi` に S の 1 拍目を送り、`NewBeat` / `NewMeasure` を送らない。最初の `NewMeasure` は S の頭で送る
7. fermata 明けの resume では、fermata の間から残っている Elapse（伸びている音の Note Off など）は、時刻が戻った分だけ遅れる。これには対処しない

鳴り始めるまでの時間: 弱起のフレーズは、開始ののりしろのあと弱起の部分から鳴るので、play・resume から最初の音までは、アウフタクトの有無によらず 480 tick になる（4/4 の `A3:` なら、時刻は S の頭 − 1440 から進み、480 tick 後に弱起が鳴る）

確認: 模擬時計で、play・resume（stop のあと、fermata 明け）から最初の Note On までが、アウフタクトなし・`A2:`・`A3:` で 480 tick になることを確かめる。play のそれ以降の出力は、5.1 のあとの出力から、時刻が「1 小節 − 開始ののりしろ」だけ早まるだけであることを確かめる。開始ののりしろの間に UI へ送る小節・拍が S の 1 拍目であることを確かめる

2026-12-07 に実装した。

- `TickGen::start(time, bpm, resume, margin)`: S を決め（resume は止めた小節。開始ののりしろの間に止めたときは、そのとき鳴らし始めるはずだった小節。0 なら 1）、`base_tick` を「S の頭 − margin」にする。margin は S の前の小節の長さまでに収める。小節番号には触らないので、S − 1 小節目の途中から進み、S の頭で小節が変わる。`start_tick()`・`start_msr()`・`in_start_margin()` で、ElapseStack と各 Elapse が開始の tick と S を知る
- `ElapseStack::start`: 開始ののりしろを、全パート（鍵盤・Violin）の `PhrLoopManager::start_lead()` の最大にする。`start_lead()` は、Normal・小節指定・Variation のうちデータのあるものの lead の最大（なければ 480）。最初にどれを鳴らすかは start のあとで composition から決まるので、すべての最大をとる。使われていなかった `first_beat`・`Part::get_start_beat()`・`PhrLoopManager::auftakt()` はなくした
- `ElapseStack::periodic`: のりしろの間は、`gen_tick` の小節頭・拍頭を捨てる（`measure_top`・`NewBeat`・Flow の和音の出力・fine の拍の判断をしない）。`update_gui` は、のりしろの間は `TickUi` に S の 1 拍目を送る
- Part: start 直後の process（のりしろの間）で、`body_next`（S の頭）から S を出し、`CmpsLoopMediator::start(S)` を呼ぶ。そのあとは前と同じで、variation を確かめ、`begin_phr_ev` で S の頭から本体を始める instance を作る
- `CmpsLoopMediator`: `start_msr: Option<i32>` を持ち、`msrtop` の start 直後の分岐を、`crnt_.msr < S`（前倒し生成）と S の頭（確定）で決める。`first_msr_num` は S
- PedalPart: start 直後の process（のりしろの間）では何もせず、S の頭で必ずループを始める（`D.[]` がなければ、S の小節から自動の damper を作る）。PedalLoop の `start` は、そのループを終える（stop で消えるので、来るのは fermata 明けの resume だけ）。`restart` で origin を置き直す処理はなくした
- Flow: `start(at)` で、次に呼ばれる時点を開始の tick にする（前は前回の再生の時点が残っていた）

前と変わること:

- play・resume から最初の音までが、アウフタクトによらず 480 tick になる（100 BPM で 600ms）。play は、フレーズが 1 小節目の頭から鳴るのは前と同じで、時刻が「1 小節 − 開始ののりしろ」だけ早まる
- resume は、再開した小節 M の頭からフレーズの頭が鳴る（前は M+1 から）。composition も M から頭に戻る（前は `first_msr_num = 1` のままで、M が composition の頭と合わないと、頭に戻らないまま進んでいた。variation を使う composition で、resume のあとに variation が鳴らなかった）
- ペダル（`D.[]`）は S の頭でループを始める。前は 0 小節目（resume は M）から `elapsed_tick` を数えたので、ループが 2 小節より長いと、最初のループが 1 小節目より後に始まっていた。自動の damper は、S の前の小節では出さない（前は 0 小節目にも出していた）
- fermata 明けの resume で、`D.[]` のペダルのループが止まらなくなる問題がなくなった。前は `restart` が origin だけを置き直し、読み位置を戻さなかったので、同じ時点で何度も処理され、`play_elapse` の assert（`debcnt < 100`）で止まっていた（ステップ 4.3 の前からある）
- 再生前に `set.meter` をしても、ペダルが 1 小節早く始まらなくなった（`change_meter261207.md` 7 章）

確認:

- `cargo test` に、`TickGen` の開始ののりしろのテスト（`start_margin`）を足した。旧 TickGen と比べるテストは、play は 1 小節、resume は 0 をのりしろとして渡し、前と同じ点から進めて比べている
- 一時的なテストで、時刻を 1ms ずつ進めて ElapseStack を動かし（散らしなし）、変更前（HEAD の feb8fee）と Note On / Off・CC#64・UI へのメッセージを比べた。テンポは既定の 100 BPM
- play（アウフタクトなし・`A2:`・`A3:`・`A4:`、のりしろの違う 2 パート、`D.[]`、variation を使う composition、stop のあとの play）: 最初の Note On は play の 600ms 後。それ以降は、変更前の出力から時刻が「1 小節 − 開始ののりしろ」だけ早まっただけで、(小節:tick) と並びは同じ（1ms 刻みでとるので、±1 tick の差はある）。自動の damper だけは、0 小節目の分がなくなった
- UI: のりしろの間の `TickUi` は 1 小節目の 1 拍目で、最初の `NewMeasure`・`NewBeat` は S の頭に出る
- resume（stop のあと、アウフタクトなし・`A3:`・composition・`D.[]`）: 最初の Note On は resume の 600ms 後で、`A3:` は弱起から、それ以外は再開した小節の頭からフレーズの頭が鳴る。composition は再開した小節から頭に戻り、play と同じ小節で variation が鳴る。`D.[]` は play と同じ並びで鳴る
- fermata 明けの resume: 再開した小節の頭の 600ms 前から進み、その小節の頭からフレーズの頭が鳴る。fermata の間から伸びていた音の Note Off と、fermata の前に作られていた Damper は、時刻が戻った分だけ遅れて出る（計画の 7 のとおり、対処しない）
- IAC Driver での間隔の実測はしていない

マニュアルの修正候補（まだ直していない）:

- `doc/manual.md` の `play`（158 行付近）・`resume`: 「play・resume してから 1 拍（480 tick）後に鳴り始める。弱起のフレーズは弱起の部分から鳴り始め、1 小節目（resume は再開した小節）の頭から本体が鳴る。resume では、composition・ペダルもその小節から頭に戻る」を足す
- `doc/manual_en.md` の `play`・`resume`: 同じ内容を英語で足す

### ステップ 6: マニュアルを直す

tick 一本化の中では行わない。拍子変更の対処（`change_meter261207.md`）が終わってから、そちらの修正候補とまとめて、一度に `doc/manual.md` / `doc/manual_en.md` を直す。修正候補は、各所の「マニュアルの修正候補」（2.3、2.4、2.5、ステップ 3、5.1、5.2）に加えて、4.2 の弱起の拍の制限（`doc/manual.md` の弱起表現機能（273 行付近）に、指定できる n（休みは 4 分音符で数えるので、4/4 なら `A2`〜`A4`、3/4・6/8 なら `A2`〜`A3`、3/8 なら `A2` だけ）、収まらない n は `Auftakt beat is out of the measure!` と出て入力が無視されること、`A1`・`A0` は弱起なしとして扱うこと）を反映する。

## 4. 注意点・リスク

- **デバッグ表示を保つ**: `<New measure! ...>` の `Max Debcnt`（1 回の `periodic` で処理したイベント数の最大）と `elapse_vec.len()` は、ステップ 2 で優先度つきキューにしても同じ意味の値を出す。小節頭に出る表示なので、ステップ 2 以降で小節頭の処理を `next_msr_top` に変えても、出るタイミングと内容を変えない
- **拍子変更をまたぐ予約**（2.2-2）: ここを曖昧にすると、拍子変更の直後に小節頭の処理が 1 回飛ぶ・二重に起きる、といったバグになりやすい
- **elastic と単調性**: elastic は「小節内位置 → 小節内位置」の変換で、小節の頭と終わりは動かないので、絶対 tick にしても小節をまたいで逆行しない。ただし swing は、`raw_tick_inmsr - 1.0` で拍の頭を前の拍に含めるため、小節頭の直後（`raw_tick_inmsr` が 1 未満）で小節内 tick が −1 になることがある（`rate` が 1.5 未満、つまり depth が小さいとき）。`gen_tick` は小節内 tick の上だけを小節の長さ未満に収めていて、下は収めていないので、絶対 tick が前の小節に 1 tick 戻る → ステップ 4.1 で、下も 0 に収めるようにした
- **fermata の再開点**: fermata 明けに通常の tick がどこから再開するか（今は小節頭 = tick 0 から）を変えない → ステップ 5.2 で、再開した小節の頭 − 開始ののりしろから進めるようにした
- **A/B の削除のタイミング**: のりしろを縮めると重なる時間が短くなるので、まだ鳴らすイベントを持つ instance を消さない → ステップ 3 で `del_a_ev` / `del_b_ev` をなくし、古い instance は新しい本体の開始で `cut_at` により終わらせるようにした
- **variation・`PhraseAs::Measure(n)` の先読み**: `Part::process` の `check_variation(future)` は composition の 1 小節先を見ている。`CmpsLoopMediator::msrtop` の `crnt_.msr == 0` / `== 1` の特別扱い（composition の前倒し生成）も 1 小節の先読みが前提 → ステップ 3 では先読みを 1 小節のまま残し、小節頭で次の小節頭から始まるものを予約して、instance は「本体の開始 − lead」で作るようにした。lead が 1 小節を超えると判断が遅れるので、超えないように弱起の拍を制限する（ステップ 4.2）。`CmpsLoopMediator` の特別扱いは、ステップ 5.2 で鳴らし始める小節からの相対にした
- **再生開始直後**: 今は start 後の 0 小節目がのりしろで、フレーズは 1 小節目から鳴る → ステップ 5.2 で、0 小節目を開始ののりしろの分だけにした
- **resume の直後**: resume（stop のあと・fermata 明け）は最初からの再生と同じ手順を通る。`PhrLoopManager::start()` が A/B の instance を消し、再開した小節 M を頭に作り直すため、M がのりしろになって鳴らず、フレーズは M+1 から頭に戻って鳴る。マニュアルの「その小節の先頭から再生を再開する」と合っていない。instance を A/B の交互にしたときからの問題と思われる。のりしろが 480 tick になれば、鳴らないのは M の最初の 480 tick だけになるので、それでよしとなる可能性が高く、今は直さない。ステップ 3 のあとで、次の 2 点を確かめる
    - M の頭の 480 tick が欠けるのを許すか（instance の開始を「M の頭 − 480」にすると、過ぎた分のイベントがすぐ鳴る）→ ステップ 5.2 で、時刻を「M の頭 − 開始ののりしろ」に戻し、M の頭からフレーズを鳴らすことにした
    - ループの続きから鳴らさず、フレーズの頭に戻るのでよいか。あわせて、`CmpsLoopMediator::start()` は `first_msr_num = 1` 固定で、composition の位置は絶対小節から決まるため、フレーズの頭と composition の頭がずれることがある（コードからの推測で、未確認）→ ステップ 5.2 で確かめ、composition も再開した小節から頭に戻すようにした
- **拍子変更時のループ**: 拍子を変えると、cmd が全フレーズを新しい拍子で変換し直して送り直す（`change_meter` → `send_all_vari_and_phrase`。各小節の、新しい小節の長さからはみ出した音は捨てられる）。送り直したフレーズは拍子が反映される次の小節頭より前に届くので、今は `add_float_part` が前の拍子の 1 小節ぶんののりしろを足し、そのあと新しい拍子で `max_loop_msr` を出している。ステップ 3 でどう動くべきかを決める（2.1）→ ステップ 3 で、のりしろを拍子によらない 480 にしたので、新しい拍子の小節頭から始まるようになった
- **のりしろの途中での入力・sync**: 小節の終わり近くで入力や sync があると、のりしろの一部がすでに過ぎている。過ぎた分のイベントはすぐ鳴る（今も同じで、悪化はしない）

## 5. 将来: いつでも loop

### 5.1 決めること

今回は決めない。ここに進むときに決めてから実装する。マニュアル（`doc/manual.md` / `doc/manual_en.md`）の更新が必要。

1. **開始の量子化**: 入力した瞬間か、次の拍頭か、次の半拍か。設定で選べるようにするか。既定は互換のため小節頭
2. **ループ長**: 3 拍のフレーズを 4/4 で入力したとき、3 拍周期で回す（ポリメーター的）か、今のように 1 小節に丸めるか。丸めない場合、入力構文で区別するか。丸めないなら `cmd/txt2seq_phr.rs` の `whole_msr_tick` / `adjust_crnt_tick` にも手が入る
3. **差し替えのタイミング**: 新しいフレーズを「今のループの終わり」で切り替えるか、「量子化点ですぐ」切り替える（追いかけ再生）か → 今のフレーズと同じか長いフレーズは、入力した時点ですぐ追いかけ再生することにした（ステップ 5）。短いフレーズとループの原点の扱いは、ここに進むときに決める
4. **composition との位相**: phrase だけ自由にして composition は小節頭のままにするか、composition も自由にするか。前者なら変更が小さい
5. **variation（`@n`）と小節指定フレーズ（`PhraseAs::Measure`）**: ループが小節頭から外れたとき、切り替えを「その phrase の次のループ先頭」で起こすか「小節頭」で起こすか
6. **auftakt**: 量子化と組み合わせたときの意味
7. **sync**: 原点を量子化点にするか、他パートのループ原点に合わせるか
8. **表示**: `PartUi` の「何小節目 / 全何小節」を、小節に丸めないループでどう表すか
9. **パターン（broken / cluster）**: 「1 小節内で完結」を「次のパターンまで / ループの終わりまで」に変えるか

### 5.2 tick 化の後にすること

tick 化の後なら、次の変更で任意の点から loop を始められる。

- ループの原点（`origin: AbsTick`）を小節頭以外に置けるようにする（ステップ 3 で原点は tick になっている）
- composition は tick で引くので、phrase loop と composition loop の始点がずれても、音の変換は破綻しない（phrase の音は鳴る時刻の和音で変換される）
- 小節単位のまま残してよいもの: テンポ・拍子変更、fine、rit. の小節数、pedal、flow、（当面は）composition の始点
## 6. 参考: 現状と設計の詳細

### 6.1 移行前の時間の扱い

ステップ 1 より前（2b1e76f）のコード。

- `CrntMsrTick { msr, tick, tick_for_onemsr, imaginary_tick }`（`elapse/tickgen.rs`）が全 Elapse に渡る「現在」
- `Elapse::next() -> (i32, i32, bool)` は (小節, 小節内 tick, floating)（`elapse/elapse_base.rs`）
- `ElapseStack::pick_up_first()` / `timing_condition()` / `next_wait()` は (msr, tick) の辞書順で比較している。`next_wait()` は内部で `msr * tick_for_onemsr + tick` に直しており、部分的に絶対 tick の考え方を使っている（ただし拍子が途中で変わると正しくない）
- TickGen の内部は `tick_from_meter_starts`（基準点からの経過 tick）で動いていて、外に出すときに小節で割っている。基準点は拍子変更、rit. 開始・終了、`set_crnt_msr`、start でリセットされる
- テンポ変更・fermata・拍子変更は小節頭でだけ反映される
- elastic（ballade / swing）は小節内の位置を入力にした変換。swing は 480 を直書きしている
- fermata は小節頭で始まり、tick を 0 で止めて、floating な Elapse（Note）だけ `imaginary_tick` で進める

小節に縛られている箇所:

| 場所 | 内容 |
|---|---|
| `elapse_part.rs` `Part::process` | 小節頭にだけ起きる。phrase / composition の切り替え判断はすべてここ |
| `phr_loop_mng.rs` `PhrLoopWrapper` / `LoopPhase` | `begin_phr` / `end_cnct` が小節番号。ループ長を小節数に切り上げ。状態を小節番号で判定 |
| `phr_loop_mng.rs` `add_float_part` | フレーズの前後に 1 小節ずつ足す |
| `phr_loop_mng.rs` `chasing_play` / `PhraseLoop::set_forward` | 追いかけ再生を経過小節数で行う |
| `phr_loop_mng.rs` `exists_msr_phr` | `PhraseAs::Measure(n)` を小節番号で判定 |
| `cmd/txt2seq_phr.rs` `whole_msr_tick` | 入力の段階でフレーズ長を小節の倍数に丸める |
| `cmps_map.rs` `CompositionMap` | 和音・damper・variation を `[msr][beat]` に展開。ループは小節単位 |
| `elapse_pedal.rs` / `elapse_flow.rs` | 1 小節ごとに処理する |
| `elapse_broken_ptn.rs` / `elapse_cluster_ptn.rs` | パターンは 1 小節内で完結 |
| `stack_elapse.rs` `measure_top` / `analyze_fine_msrtop` | 拍子変更・fine を小節頭で処理 |
| `PartUi`（`msr_in_loop`, `all_msrs`） | 「何小節目 / 全何小節」で表示 |

小節をまたぐ繰り上げ処理があるだけのもの（ステップ 2 で単純になる）: `elapse_note.rs` の note off 時刻、`floating_tick.rs` の `convert_to_real` / `disperse_tick`、`elapse_loop_phr.rs` `note_on_at_the_same_time` のアルペジオのずらし、`elapse_cluster_ptn.rs` / `elapse_flow.rs` の同種の処理。

### 6.2 MeterMap・「現在」・Elapse trait

実装（`elapse/meter_map.rs`、`elapse/tickgen.rs`、`elapse/elapse_base.rs`）の要点。

```rust
/// 再生開始（小節 0 の頭）からの通算 tick
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AbsTick(i32);
// 演算は必要なものだけ用意する（AbsTick + i32 → AbsTick、AbsTick - AbsTick → i32 など）

/// 次に呼ばれる時点。derive(Ord) は書いた順に並ぶので、At(t) はどれも Finished より前になる
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NextTick {
    At(AbsTick),
    Finished,
}

/// 拍子が変わった点の記録。拍子は小節頭でしか変わらないので、区間はきれいに分かれる
struct MeterSeg {
    start_tick: AbsTick,  // この拍子が始まった絶対 tick
    start_msr: i32,       // そのときの小節番号
    meter: Meter,
    tick_for_onemsr: i32,
    tick_for_beat: i32,
}
pub struct MeterMap { segs: Vec<MeterSeg> }   // start_tick の昇順。先頭は tick 0 / 小節 0

impl MeterMap {
    pub fn reset(&mut self, meter: Meter);                  // 一つの拍子に作り直す（未再生時）
    pub fn reserve(&mut self, now: AbsTick, meter: Meter);  // now より後の最初の小節頭から meter
    pub fn reserve_at_msr(&mut self, msr: i32, meter: Meter); // msr 小節目の頭から。それより後の予約は取り消す
    pub fn to_msr_tick(&self, t: AbsTick) -> (i32, i32);    // UI・小節単位の処理用
    pub fn msr_top(&self, msr: i32) -> AbsTick;             // 小節頭の絶対 tick
    pub fn next_msr_top(&self, t: AbsTick) -> AbsTick;      // t より後の最初の小節頭
    pub fn next_beat_top(&self, t: AbsTick) -> AbsTick;
    pub fn meter_at(&self, t: AbsTick) -> Meter;
    pub fn next_change_msr(&self, after_msr: i32) -> Option<i32>; // 次に拍子が変わる小節（rit. の延期に使う）
    pub fn latest_meter(&self) -> Meter;                    // 予約を含めた最後の拍子
    pub fn latest_tick_for_onemsr(&self) -> i32;            // 同じく 1 小節の tick 数（弱起の長さに使う）
}

pub struct CrntTick {
    pub tick: AbsTick,                   // 現在の絶対 tick（elastic 適用後）
    // 以下は小節単位の処理のための値
    pub msr: i32,
    pub tick_in_msr: i32,
    pub tick_for_onemsr: i32,
    pub imaginary_tick: Option<AbsTick>, // fermata 中に floating な Elapse だけが使う tick
}

// Elapse trait
fn next(&self) -> (NextTick, bool);   // (次に呼ばれる時点, floating)
fn start(&mut self, at: AbsTick);
fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack);
```

- 拍子が変わっても絶対 tick は単調に増え続ける。換算は最後の区間を先に見れば済むので、コストは問題にならない
- 未再生時の `MsgSet::CurrentMsr` は、現在の拍子で `msr * tick_for_onemsr` として MeterMap を作り直す
- `Finished` を返した Elapse は優先度つきキューに入れない。`Option<AbsTick>` は `None` が前に並ぶので、比較キーに使えない
- `timing_condition` は `tick <= crnt.tick`（floating なら `imaginary_tick`）、`next_wait` は `next - crnt` がそのまま残り tick になる
- `PhraseLoop` と `PedalLoop` は、`origin: AbsTick` から `crnt.tick - origin` / `origin + t` で計算する。小節で数える `Loop` trait（`calc_serial_tick` / `gen_msr_tick`）はなくした（ステップ 4.3）

### 6.3 TickGen の変え方

- `tick_from_meter_starts` を、絶対 tick の基準点 `base_tick` + 基準点からの経過（f64）にする。テンポ変更・rit. で基準点をリセットしても、絶対 tick は連続させる
- 拍子変更は MeterMap に区間を追記するだけになり、tick の基準はリセット不要
- elastic: 絶対 tick → 小節頭と小節内位置 → 小節内位置を変換 → 小節頭に足し戻す。swing は 1 拍が 480 tick（x/4）のときだけ効かせる（2.3）
- rit.: RitGen は前と同じく、rit. を始めた小節の頭からの積算 tick を出す。`base_tick` をその小節頭にして足す。rit. の間は拍子が変わらない（2.4）。rit. は、RitGen が終わりを返すか、rit. が終わる小節（`rit_end_msr`）に入ったところで終える
- fermata: fermata は小節頭で始まり、`tick` をその小節頭で止める。`imaginary_tick = 小節頭 + 経過` で、次の小節頭の 1 tick 前で止める
- `gen_tick()` の戻り値 `(new_msr, new_beat, beat_num)` は、前回と今回の絶対 tick の間に `next_msr_top` / `next_beat_top` があるかで判定する

### 6.4 のりしろ 480 tick とアウフタクト

移行前の仕組み: Part ごとの `PhrLoopManager` が `PhraseLoop` の instance を A/B 交互に作る。`add_float_part` でフレーズの前後に 1 小節ずつ足し（アウフタクトありは後ろだけ）、次の instance を「今の instance の終了 1 小節前の小節頭」に作る。古い instance は、新しい instance の本体が始まる小節頭で `del_a_ev` / `del_b_ev` によって消される。

移行前の 1 小節ののりしろは 2 つの役割を兼ねていた:

| 役割 | 移行前の実装 | 必要な長さ |
|---|---|---|
| ① 前にずれる音を置く場所 | イベントを 1 小節後ろにずらして前を空ける | 下の表の合計 |
| ② 次のループで何を鳴らすかを決める時点 | 終了 1 小節前の小節頭の `PhrLoopManager::msrtop`（新フレーズ、variation、`PhraseAs::Measure`、削除、key 変更） | 小節である必要はない |

①の「前にずれる音」:

| 原因 | ずれる量 |
|---|---|
| 装飾音符 | 1 音 60 tick（`ACCIACCATURA_LENGTH`）× 個数。頭の音に付けるとフレーズの開始より前に出る |
| floating（アルペジオ） | 最大 120 tick（`FloatingTick::max_front_disperse()`） |
| 散らし（正規分布） | σ = 5ms（`note_time_dispersed()`）。速いテンポでも数十 tick |

装飾音符 2〜3 個とアルペジオが重なっても 300 tick 程度なので、480 tick で足りる。後ろののりしろは実際には使われていない（古い instance は新しい instance の本体の始まりで消される）ので 0 にできる。

```
instance A:  |480|=========== 本体 ===========|
                                         ^ B の開始点（判断・生成）= B の本体の開始 - 480
instance B:                          |480|=========== 本体 ===========|
```

アウフタクト: 今は `A3:` と書くと、cmd が 1〜2 拍目に 4 分休符を入れて 1 小節にそろえ（`txt2seq_phr.rs` `divide_atrb`）、elapse はその弱起の小節を前ののりしろの代わりに使っている。新しい方式では弱起の開始位置の 480 tick 前を instance の開始にする。

```
弱起の開始（データ内の tick） = (beat - 1) * 480     // 休符は 4 分音符なので拍子の分母によらない
弱起の長さ                    = tick_for_onemsr - 弱起の開始
instance の開始               = 本体の開始 - 弱起の長さ - 480
重なる長さ                    = 弱起の長さ + 480      // アウフタクトなしは 480
```

アウフタクトなしは「弱起の長さ = 0」の場合なので、2 つの場合を 1 つの式で扱える。cmd の休符の付け方は変えず、elapse が前の休符の分を読み飛ばす。

判断の時点が移ることの効果:

- 切り替えの締め切りが「最後の小節に入る前」から「ループが終わる 480 tick 前」になる
- 今は小節頭に、拍子変更、composition の切り替え、pedal・flow の生成、fine、全 Part の phrase 判断と instance 生成が集まっている。instance の生成が小節頭から離れる
- ただし全パートが同じ小節頭から同じ長さでループしていると、各パートの開始点は同じ tick にそろう。パート間で分散するのではなく、小節頭の処理から切り離されるのが効果（アウフタクトのあるパートは自然に別の時点になる）

## 付録: 演奏スレッドの無駄を減らしたこと

tick の一本化とは別の作業として、2026-11-27 に行った。目に見える振る舞いは変えていない。負荷は実測せず、コードを読んで明らかな無駄から直した。

- 音ごとに作っていたデバッグ用文字列を、`verbose` のときだけ作るようにした（`elapse_note.rs` の `deb_txt!`）。あわせて、`verbose` でのビルドが通らなかった 2 か所を直した
- `PhraseLoop::generate_event` / `check_next_evt_and_set_floating` / `set_forward` で、フレーズ全体やイベントをコピーせず参照で回すようにした
- instance を作るとき、`phr_stock` を丸ごと `clone()` してさらに `to_vec()` していたのをやめた（`gen_phr_alternately` / `PhrLoopWrapper::new`）
- broken / cluster パターンに `analys` をコピーして渡していたのをやめ、参照で渡すようにした（パターンは `new` で読むだけなので、持たない）
- `ElapseStack::destroy_finished_elps` を `retain` にした（1 個消すたびに先頭から探し直していた）

それでも負荷が気になるときの案:

- **準備と切り替えを分ける**: 次の instance を前もって作っておき（材料が変わったら作り直す）、instance の開始点では `elapse_vec` に入れるだけにする。材料は phr_stock、keynote、turnnote、テンポ、拍子、次に使う variation
- **準備を空き時間に回す**: `next_wait()` が余裕ありと判断したとき、休む前に後回しにしてよい仕事（上の準備、composition の展開、pedal の生成、UI 用の計算）を待ち行列から 1 件処理する。仕事ごとに期限を付け、期限までに空き時間が来なければその場で実行する（最悪でも今と同じ）
