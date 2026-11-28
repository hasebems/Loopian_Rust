# elapse の時間表現を tick に一本化する検討（構想段階）

2026-11-27 時点の考察。まだ実装はしていない。

## 1. 目的

1. 演奏中の位置を `msr / tick`（小節番号 + 小節内 tick）ではなく、**再生開始からの通算 tick（絶対 tick）だけ**で表す。UI に出す measure / beat はそこから換算する
2. PhrLoopManager の A/B 二つの instance ののりしろを、1 小節から **480 tick** に縮める
3. （将来）小節頭でしか loop が始まらない今の仕様をやめ、任意のタイミングで loop を始められるようにする

## 2. 決めたこと

### 2.1 方針

- **当面、目に見える仕様は変えない**。1〜2 は「何が鳴るか」も、画面やコンソールに出るもの（デバッグ用の `println!` を含む）も変えずに行う。3 はその後に仕様を決めてから行う。ただし、演奏中の `set.meter` の動きは今と同じでなくてよく、是々非々で決める
- **MeterMap（小節の目盛り）は演奏スレッドだけが持ち、絶対 tick と小節・拍の変換は elapse の中で行う**。スレッド間では共有しない
- **小節という概念は残す**。拍子・テンポ変更、fine、rit.、composition、pedal、flow は小節・拍に結びついている。「時刻は絶対 tick、小節は絶対 tick から引く目盛り」と分ける
- **のりしろは 480 tick の定数にする**。**こうすることで、次のループの中身を決める時点が「終了 1 小節前の小節頭」から「本体の開始の 480 tick 前」に移る**。切り替えの締め切りが遅くなり、判断が小節頭から切り離される。これは**仕様ではなく非機能性能の改善**として、今回やりたいことの一つ

### 2.2 実装の前提

| # | 内容 | 決定 |
|---|---|---|
| 1 | 絶対 tick の型と、最大小節数 | 中身は `i32` の newtype（`struct AbsTick(i32)`）。小節内 tick（`i32`）と混ぜるとコンパイルエラーになる。最大小節数は 99999 とし、99999 小節目が終わったら再生を止める（4/4・120 BPM で約 55 時間）。99999 小節でも、1 小節が 21474 tick（4/4 で約 11 小節ぶん）までなら i32 に収まる。「起きない」は番兵の値（今の `FULL` = 10000 小節）ではなく、`next()` の戻り値の enum（`NextTick::Never`）で表す（6.2） |
| 2 | 拍子変更を予約したときの、小節頭の tick | 拍子変更は入力した時点ではなく、次の小節頭で反映される（`beat_stock` に置いておき、`measure_top` で TickGen に渡す）。そのため、予約が入ると、その先の小節頭の tick が変わる（例: 4/4 の途中で 3/4 を予約すると、2 つ先の小節頭は今から 1920+1920 ではなく 1920+1440 になる）。予約も MeterMap に「次の小節頭から 3/4」として入れる。Elapse は小節頭の tick を持ち続けず、いつも MeterMap に聞く。こうすると、Elapse 側は予約を意識しなくてよい |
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

途中のステップで全体が正しく動く必要はない。途中の状態を正しく動かすためだけの実装はしない。`cargo test` と、CLAUDE.md の約束の IAC Driver の Note On の間隔の確認は、動く状態になった区切りで行う。ステップ 1〜2 は振る舞いを変えないので、同じ入力で Note On の並びが変わらないことを確かめられる。ステップ 3 も仕様は変えないが、次のループの中身を決める時点が変わる（2.1）

### ステップ 1: MeterMap を作り、TickGen が絶対 tick を出す

詳細: 6.2, 6.3

1. 名前を変える（2.2-3）。振る舞いは変わらない
2. `MeterMap` を作る（2.2-2 の拍子変更の予約も含める）
3. `TickGen` が絶対 tick を出すようにし、`CrntTick` に `tick: AbsTick` を足す
4. 99999 小節目が終わったら再生を止める（2.2-1）
5. 単体テスト: `gen_tick()` は `Instant` を引数に取るので、合成した時刻で決定的にテストできる。今の TickGen と同じ (msr, tick) が出ることを、拍子変更・テンポ変更・rit.・fermata・elastic を含めて確認する

### ステップ 2: Elapse を絶対 tick に

詳細: 6.2

1. `Elapse::next()` を `(NextTick, bool)` にする。`timing_condition` を tick 比較にする
2. `pick_up_first` / `next_wait` を優先度つきキュー（tick, 優先度）にする。今は 1 イベント処理するたびに全 Elapse を走査している（Note も Elapse なので、和音が多いほど遅い）。比較キーが整数 1 つになるこのステップで行うのが一番手間が少ない
3. Note / Pedal / Flow / BrokenPattern / ClusterPattern / FloatingTick の小節繰り上げ・繰り下げの処理を消す
4. 小節頭で起きる Elapse は `next()` で `meter_map.next_msr_top(now)` を返す

影響範囲が一番広い（全 Elapse の `next()` と `process()`）が、変更自体は機械的。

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

## 4. 注意点・リスク

- **デバッグ表示を保つ**: `<New measure! ...>` の `Max Debcnt`（1 回の `periodic` で処理したイベント数の最大）と `elapse_vec.len()` は、ステップ 2 で優先度つきキューにしても同じ意味の値を出す。小節頭に出る表示なので、ステップ 2 以降で小節頭の処理を `next_msr_top` に変えても、出るタイミングと内容を変えない
- **拍子変更をまたぐ予約**（2.2-2）: ここを曖昧にすると、拍子変更の直後に小節頭の処理が 1 回飛ぶ・二重に起きる、といったバグになりやすい
- **elastic と単調性**: elastic は「小節内位置 → 小節内位置」の変換で、小節の頭と終わりは動かないので、絶対 tick にしても小節をまたいで逆行しない。swing の `raw_tick_inmsr - 1.0` まわりは、拍頭付近で 1 tick 程度戻らないか確認する
- **fermata の再開点**: fermata 明けに通常の tick がどこから再開するか（今は小節頭 = tick 0 から）を変えない
- **A/B の削除のタイミング**: のりしろを縮めると重なる時間が短くなる。`del_a_ev` / `del_b_ev` を tick に変えるとき、まだ鳴らすイベントを持つ instance を消さない
- **variation の先読み**: `Part::process` の `check_variation(future)` は composition の 1 小節先を見ている。`CmpsLoopMediator::msrtop` の `crnt_.msr == 0` の特別扱い（composition の前倒し生成）も 1 小節の先読みが前提。ステップ 3 では「次の本体の開始位置の variation」を絶対 tick で引く形に書き直す
- **`PhraseAs::Measure(n)`**: 今は小節頭で `crnt_.msr + 1 == n` を見ている。ステップ 3 では「n 小節目の頭 − のりしろ」で判断する
- **再生開始直後**: 今は start 後の 0 小節目がのりしろで、フレーズは 1 小節目から鳴る。これは仕様なので変えない。instance の開始を「1 小節目の頭 − 480」にする
- **resume の直後**: resume（stop のあと・fermata 明け）は最初からの再生と同じ手順を通る。`PhrLoopManager::start()` が A/B の instance を消し、再開した小節 M を頭に作り直すため、M がのりしろになって鳴らず、フレーズは M+1 から頭に戻って鳴る。マニュアルの「その小節の先頭から再生を再開する」と合っていない。instance を A/B の交互にしたときからの問題と思われる。のりしろが 480 tick になれば、鳴らないのは M の最初の 480 tick だけになるので、それでよしとなる可能性が高く、今は直さない。ステップ 3 のあとで、次の 2 点を確かめる
    - M の頭の 480 tick が欠けるのを許すか（instance の開始を「M の頭 − 480」にすると、過ぎた分のイベントがすぐ鳴る）
    - ループの続きから鳴らさず、フレーズの頭に戻るのでよいか。あわせて、`CmpsLoopMediator::start()` は `first_msr_num = 1` 固定で、composition の位置は絶対小節から決まるため、フレーズの頭と composition の頭がずれることがある（コードからの推測で、未確認）
- **拍子変更時のループ**: 拍子を変えると、cmd が全フレーズを新しい拍子で変換し直して送り直す（`change_meter` → `send_all_vari_and_phrase`。各小節の、新しい小節の長さからはみ出した音は捨てられる）。送り直したフレーズは拍子が反映される次の小節頭より前に届くので、今は `add_float_part` が前の拍子の 1 小節ぶんののりしろを足し、そのあと新しい拍子で `max_loop_msr` を出している。ステップ 3 でどう動くべきかを決める（2.1）
- **のりしろの途中での入力・sync**: 小節の終わり近くで入力や sync があると、のりしろの一部がすでに過ぎている。過ぎた分のイベントはすぐ鳴る（今も同じで、悪化はしない）
- **優先度つきキューの入れ直し**: `process()` のあとで `next()` が変わるので、処理したら入れ直す。外から `set_destroy()` されたものは、取り出したときに捨てる（遅延削除）

## 5. 将来: いつでも loop

### 5.1 決めること

今回は決めない。ここに進むときに決めてから実装する。マニュアル（`doc/manual.md` / `doc/manual_en.md`）の更新が必要。

1. **開始の量子化**: 入力した瞬間か、次の拍頭か、次の半拍か。設定で選べるようにするか。既定は互換のため小節頭
2. **ループ長**: 3 拍のフレーズを 4/4 で入力したとき、3 拍周期で回す（ポリメーター的）か、今のように 1 小節に丸めるか。丸めない場合、入力構文で区別するか。丸めないなら `cmd/txt2seq_phr.rs` の `whole_msr_tick` / `adjust_crnt_tick` にも手が入る
3. **差し替えのタイミング**: 新しいフレーズを「今のループの終わり」で切り替えるか、「量子化点ですぐ」切り替える（追いかけ再生）か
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

### 6.1 現状の時間の扱い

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

```rust
/// 再生開始（小節 0 の頭）からの通算 tick
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AbsTick(i32);
// 演算は必要なものだけ用意する（AbsTick + i32 → AbsTick、AbsTick - AbsTick → i32 など）

/// 次に呼ばれる時点。derive(Ord) は書いた順に並ぶので、At(t) はどれも Never より前になる
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NextTick {
    At(AbsTick),
    Never,
}

/// 拍子が変わった点の記録。拍子は小節頭でしか変わらないので、区間はきれいに分かれる
struct MeterSeg {
    start_tick: AbsTick,  // この拍子が始まった絶対 tick
    start_msr: i32,       // そのときの小節番号
    meter: Meter,
    tick_for_onemsr: i32,
}
pub struct MeterMap { segs: Vec<MeterSeg> }   // start_tick の昇順。追記のみ（+ 拍子変更の予定）

impl MeterMap {
    fn to_msr_tick(&self, t: AbsTick) -> (i32, i32);   // UI・小節単位の処理用
    fn msr_top(&self, msr: i32) -> AbsTick;            // 小節頭の絶対 tick
    fn next_msr_top(&self, t: AbsTick) -> AbsTick;     // t より後の最初の小節頭
    fn next_beat_top(&self, t: AbsTick) -> AbsTick;
}

pub struct CrntTick {
    pub tick: AbsTick,                   // 現在の絶対 tick（elastic 適用後）
    pub imaginary_tick: Option<AbsTick>, // fermata 中に floating な Elapse だけが使う tick
    // 以下は小節単位の処理のための派生値（MeterMap から出す）
    pub msr: i32,
    pub tick_in_msr: i32,
    pub tick_for_onemsr: i32,
}

// Elapse trait
fn next(&self) -> (NextTick, bool);   // (次に呼ばれる時点, floating)
fn start(&mut self, at: AbsTick);
fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack);
```

- 拍子が変わっても絶対 tick は単調に増え続ける。換算は最後の区間を先に見れば済むので、コストは問題にならない
- 未再生時の `MsgSet::CurrentMsr` は、現在の拍子で `msr * tick_for_onemsr` として MeterMap を作り直す
- `Never` を返した Elapse は優先度つきキューに入れない。`Option<AbsTick>` は `None` が前に並ぶので、比較キーに使えない
- `timing_condition` は `tick <= crnt.tick`（floating なら `imaginary_tick`）、`next_wait` は `next - crnt` がそのまま残り tick になる
- `Loop::calc_serial_tick` / `gen_msr_tick` は `crnt.tick - origin` / `origin + t` になり、ほぼ不要になる

### 6.3 TickGen の変え方

- `tick_from_meter_starts` を、絶対 tick の基準点 `base_tick` + 基準点からの経過（f64）にする。テンポ変更・rit. で基準点をリセットしても、絶対 tick は連続させる
- 拍子変更は MeterMap に区間を追記するだけになり、tick の基準はリセット不要
- elastic: 絶対 tick → 小節頭と小節内位置 → 小節内位置を変換 → 小節頭に足し戻す。swing は 1 拍が 480 tick（x/4）のときだけ効かせる（2.3）
- rit.: `RitBase::init` の `total_tick` は「N 小節先の小節頭まで」なので、`meter_map.msr_top(crnt_msr + bar + 1) - start` で出せる
- fermata: 止めた絶対 tick を保持し、`imaginary_tick = 止めた tick + 経過`
- `gen_tick()` の戻り値 `(new_msr, new_beat, beat_num)` は、前回と今回の絶対 tick の間に `next_msr_top` / `next_beat_top` があるかで判定する

### 6.4 のりしろ 480 tick とアウフタクト

今の仕組み: Part ごとの `PhrLoopManager` が `PhraseLoop` の instance を A/B 交互に作る。`add_float_part` でフレーズの前後に 1 小節ずつ足し（アウフタクトありは後ろだけ）、次の instance を「今の instance の終了 1 小節前の小節頭」に作る。古い instance は、新しい instance の本体が始まる小節頭で `del_a_ev` / `del_b_ev` によって消される。

今の 1 小節ののりしろは 2 つの役割を兼ねている:

| 役割 | 今の実装 | 必要な長さ |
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
