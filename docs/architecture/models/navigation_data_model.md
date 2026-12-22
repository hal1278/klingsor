# Navigation Data Model

この文書は normalized broadcast navigation data, ephemeris selection and switching, transmission timing and signal phase consistency, and LNAV message generation の settled contract と不変条件を定義する.

個別の Rust struct field, bit layout, 関数 signature の正本は実装コードと Rustdoc とし, この文書では再定義しない.

## Scope

navigation data model は `klingsor-nav` が所有する放送航法データと, `klingsor-waveform`・`klingsor-engine` との横断契約を定義する.

current scope の対象は GPS/QZSS L1 C/A LNAV である.

## Usage Separation And Data Scope

衛星状態の計算 (`SignalBlockStateProvider`) と航法メッセージの生成 (`CodeSynthesisInputProvider`) は独立した用途であり, それぞれ別の declarative specification (`BroadcastNavigationSourceSpec` と `NavigationMessageSpec`) を持つ.

- 単一のルート `NavigationData` 派生階層は導入しない.
- `BroadcastNavigationData` は放送航法データの正規化済み集合を表し, SP3 精密暦や TLE などの非放送軌道データは含めない. 将来の非放送軌道データは独立した横並びの型と対応する provider family として追加する.
- GPS/QZSS LNAV の個別レコード型は `LnavEphemeris` とする (`Entry` suffix は付けない). GPS と QZSS は共通の型で表し, コンステレーション差は型内の値 (`SatelliteId`, `FitInterval` 等) と評価器・エンコーダ側で扱う.
- current scope で状態計算と航法メッセージ生成が同一の RINEX Navigation ソースを参照する場合, run 開始時に 1 回だけ正規化し, 同じ `BroadcastNavigationData` を共有する.

## Normalization, Time Semantics, And Deduplication

RINEX 3.0x (`G`, `J`) および RINEX 4.0x (`EPH Gxx LNAV`, `EPH Jxx LNAV`) は同一の `LnavEphemeris` へ正規化する. mixed RINEX ファイル内の他コンステレーションや非 LNAV レコードは対象外として読み飛ばす. RINEX ヘッダの電離層・UTC・うるう秒パラメータは current scope の必須要件に含めない.

- **衛星識別子**: PRN 番号の範囲と RINEX satellite id (`Gxx`, `Jnn` → `192 + nn`) の変換規約は `domain_model.md` に従う.
- **時刻と連続 GPS week**: `toc`, `toe`, 任意の `ttr` は `GpstTime` で保持する. 連続 GPS week は `toe` から一意に導出し重複保持しない. RINEX の `gps_week` は非負の連続 GPS week を要求し, 10-bit wrap の暗黙補完は行わない. `toe_s` は finite かつ `[0, 604800)` を要求し, `|toe - toc| <= 302_400 s` を検査する. `ttr` が存在する場合は, `ttr_s` が finite かつ `[-604_800, 1_209_600)` であることを検査したうえで `toe` 基準の半週 (`±302_400 s`) へ週解決する (MRTKLIB `adjweek` 互換).
- **欠損と `0` の区別**: 空欄になり得る項目 (`ttr`, `fit_interval`, `l2_p_data_flag`) は `Option` で保持し, 欠損を暗黙に `0` 補完しない. `fit_interval` は GPS の時間数 (`Hours`) と QZSS の 1-bit フラグ (`Flag`) を型で区別し, GPS は `> 0.0` を `Hours`, `0.0` または空欄を `None`, 負値・非有限を validation error とする. QZSS は厳密な `0` を公称 2 h (`Flag(false)`), 厳密な `1` を拡張 >2 h (`Flag(true)`), 空欄を `None`, それ以外を validation error とする.
- **厳密バリデーションとパーサ保持要件**: パーサは採用 crate の有無によらず, 生の数値と空欄を暗黙の丸め・切り捨て・`0` 埋めなしに正規化バリデーション層へ渡す. 軌道・時計・`tgd` は finite を要求し (`sqrt_a > 0`, `0 <= eccentricity < 1`), 離散フィールド (`iode`, `iodc`, `sv_health`, `code_on_l2`, `l2_p_data_flag`) は厳密な整数かつ範囲内であることを要求する. `(iodc & 0xFF) == iode` を必須とする. RINEX の `sv_accuracy` [m] は非負 finite を要求し, IS-GPS-200 上限表 (MRTKLIB `uraindex` 互換) で 4-bit `ura_index` (`0..=15`) へ正規化する. `sv_health != 0` のレコードも正規化時には破棄せず保持する.
- **重複排除と矛盾検出**: 重複キーは `(satellite, toe, iode, iodc)` とする.
  - 軌道・時計・`tgd` の実数フィールドは, 同一の LNAV 量子化整数値へ丸められる差までを一致とみなし (値に差があれば警告), 異なる整数値になる差は validation error とする.
  - 必須離散フィールド (`toc`, `sv_health`, `ura_index`, `code_on_l2`) は完全一致必須とし, 不一致は validation error とする.
  - 任意フィールド (`fit_interval`, `l2_p_data_flag`) で片方が `Some`・片方が `None` の場合は `Some` を採用して統合し警告を出す. 両方 `Some` で値が異なる場合は validation error とする.
  - 代表レコードは最早の `ttr` (`Some` 優先, 同率時は先頭) を採用する.

## Transmission Timing, Satellite Clock, And Phase Consistency

current scope (固定受信機, 受信機時計バイアス/ドリフト 0, 大気遅延なし) の物理時刻と位相は次の関係を満たす.

- **GPST 受信時刻 ($t_{\mathrm{rx}}$)**: `start_time` と `(BlockSpec, BlockEpoch.first_sample_index)` から厳密に導出する.
- **幾何送信時刻 ($t_{\mathrm{tx}}$)**: `Inertial` 上の光時間方程式 $t_{\mathrm{tx}} = t_{\mathrm{rx}} - \tau_{\mathrm{geom}}$ の解とする (Sagnac 効果は frame model により包含される).
- **L1 C/A 衛星信号送信時刻 ($t_{\mathrm{sv,L1}}$)**: $t_{\mathrm{sv,L1}} = t_{\mathrm{tx}} + \Delta t_{\mathrm{sv}}(t_{\mathrm{tx}}) - T_{GD}$.
- **時計補正と $T_{GD}$ の分離**: `klingsor-nav` のエフェメリス評価は相対論補正 $\Delta t_r$ を含み $T_{GD}$ を含まない衛星時計誤差 $\Delta t_{\mathrm{sv}}$ (および相対論ドリフト込みの時計ドリフト) と, $T_{GD}$ を分離して返す (MRTKLIB `eph2pos` と整合し, 群遅延の二重適用を防ぐ).
- **コード位相・LNAV ビット・コードドップラー**: L1 C/A コード位相と 20 ms LNAV ビット位置は同じ $t_{\mathrm{sv,L1}}$ (`GpstTime` の整数演算) から導出する. `WaveformSynthesizer` は provider family によらず $f_{\mathrm{code,rx}} = f_{\mathrm{code}} (1 + f_d / f_{\mathrm{L1}})$ のコードドップラーを適用する.
- **キャリア位相と $T_{GD}$**: scenario `start_time` $t_0$ を基準とする $t_{\mathrm{rx}}$ における複素 IF キャリア位相 (cycles) は次で定義し, $(f_{\mathrm{L1}} - f_{\mathrm{LO}})(t_{\mathrm{rx}} - t_0)$ を長時間実行でも精度劣化なく計算する. コード群遅延である $T_{GD}$ はキャリア位相へ加えない.
  $$\phi_{\mathrm{IF}}(t_{\mathrm{rx}}) = (f_{\mathrm{L1}} - f_{\mathrm{LO}})(t_{\mathrm{rx}} - t_0) - f_{\mathrm{L1}}\left(\tau_{\mathrm{geom}}(t_{\mathrm{rx}}) - \Delta t_{\mathrm{sv}}(t_{\mathrm{tx}})\right) \pmod 1$$
- **ブロック平均ドップラー (1 次モデル)**: `BroadcastEphemeris` はブロック先頭 $t_{\mathrm{rx},k}$ と次ブロック先頭 $t_{\mathrm{rx},k+1}$ (間隔 $T_b$) の遅延・時計差分からブロック区間平均ドップラーを次で計算する.
  $$f_{d,k} = -f_{\mathrm{L1}} \frac{(\tau_{\mathrm{geom},k+1} - \Delta t_{\mathrm{sv},k+1}) - (\tau_{\mathrm{geom},k} - \Delta t_{\mathrm{sv},k})}{T_b}$$
  エフェメリス切替が起きない区間では, これによりブロック境界の厳密なキャリア位相連続性 (および $T_{GD}$ 不変時のコード位相連続性) が保たれる.

## Ephemeris Selection And Switching

LNAV エフェメリス選択は `klingsor-nav` の単一の純粋・決定的関数として一元化する. 30 秒フレーム境界の規約は LNAV 専用として閉じ込め, 将来の他メッセージ方式 (CNAV, CNAV-2 等) のフレーミングを制約しない.

- **選択時刻と 30 秒フレーム揃え**: 選択の時間軸は $t_{\mathrm{sv,L1}}$ とし, 所属する 30 秒 LNAV フレーム先頭 (`frame_start_lnav(t_sv_l1)`) へ整数切り下げした時刻 $t_{\mathrm{sel}}$ で評価する. これにより前ブロック状態に依存せず, 同一 30 秒フレーム途中での `IODE`/`IODC` 切替を構造的に防ぐ. 光時間計算時は $t_{\mathrm{rx}}$ で仮選択して $t_{\mathrm{sv,L1}}$ を求め, 選択結果が変わった場合のみ 1 回再評価する.
- **有効区間 (`fit_interval`)**: $|t_{\mathrm{sel}} - t_{\mathrm{oe}}| \le \Delta t_{\mathrm{half}}$ を満たす候補のみ有効とする. GPS は `Hours(h)` なら `±(h / 2)`, `None` なら公称 `±7200 s`. QZSS は `Flag(false)` または `None` なら公称 `±3600 s`, `Flag(true)` なら保守的に `±7200 s` とする. 有効候補が 0 件の場合は外挿せず明示エラーとする.
- **順位付けとタイブレーク**: 主基準は $|t_{\mathrm{sel}} - t_{\mathrm{oe}}|$ 最小 (MRTKLIB `seleph` 互換; `ttr <= t_sel` は必須フィルタにしない). ファイル順に依存しない決定的なタイブレーク順は「より新しい `toe` → `ttr <= t_sel` を満たす最大 `ttr` → 最小の `Some(ttr)` → 最大 `iodc` → 最大 `iode`」とする.
- **SV health 方針**: 候補選定は時刻とタイブレークのみで行う (unhealthy 時に古い healthy レコードへ黙ってフォールバックしない). current scope では, 設定された信号に対して `sv_health != 0` のレコードが選ばれても実行を止めず, 警告を出したうえでそのまま軌道・時計評価および LNAV 符号化を行う. ブロックを跨ぐ重複警告の抑制は呼び出し側 (provider 側) の責務とする.
- **切替境界の扱いと連続性**:
  - エフェメリス切替が起きない区間では, ブロック平均ドップラーによりブロック境界のキャリア/コード位相連続性を保つ (定常時は端点評価キャッシュを再利用してよい).
  - 切替境界では, 状態生成はブロック先頭フレームで選んだ $E_k$ でブロック両端 ($t_{\mathrm{rx},k}$, $t_{\mathrm{rx},k+1}$) を評価し, 暦の段差による偽ドップラースパイクを防ぐ.
  - 次ブロックで選択エフェメリスが変わった場合 ($E_{k+1} \neq E_k$) は, 旧エフェメリスの端点評価キャッシュを破棄して $E_{k+1}$ で新規評価する (物理的な暦・時計・$T_{GD}$ の微小段差は次ブロック先頭で反映される).
  - ブロックが 30 秒フレーム境界を跨ぐ場合でも, LNAV 生成は各 20 ms ビットが属する 30 秒フレームごとに選択を解決する. 状態生成と LNAV 生成が同一の `BroadcastNavigationData` を共有する場合, 同一の選択評価時刻に対して同じ選択関数を呼ぶことにより一致を保証する (30 秒境界を跨ぐ単一ブロック内では, LNAV 側の境界後ビットが先行して新フレームへ切り替わり, 状態生成は次ブロックで切り替わる).

## LNAV Message Generation

LNAV メッセージ生成は IS-GPS-200 および IS-QZSS-PNT に準拠する.

- **SF1–3 マッピング**: `WN` (10 bit) は現在放送中 30 秒フレームの連続 GPS week `mod 1024` とする. 実数パラメータは IS-GPS-200 のスケーリング (IS-GPS-200 の $\pi$ を使用) で量子化し, ビット幅超過や 16 秒グリッド外の `toc`/`toe` はサイレント丸め・飽和せず明示エラーとする. `AODO` は `0x1F`, SF1 予約ビットは `0`, `fit_interval = None` は `0` とする. `l2_p_data_flag = None` は QZSS では `0`, GPS では明示エラーとする.
- **TLM / HOW**: TLM プリアンブルは固定値 `0x8B` とし, 時刻依存項目である HOW の `TOW-count` (「次の 6 秒サブフレーム先頭時刻」の 6 秒カウント, `mod 100_800`) と `subframe_id` (`1..=5`) は $t_{\mathrm{sv,L1}}$ から整数演算で求める.
- **SF4–5 ポリシー (current scope)**: 正規 TLM / HOW と IS-GPS-200 Dummy SV (`data_id = 1`, `sv_id = 0`) および alternating `1`/`0` パターン＋正規パリティを出力し, 意図しないアルマナック・電離層・UTC 情報を注入しない.
- **パリティ連鎖と独立生成**: IS-GPS-200 Hamming `(32, 26)` パリティに従い, 各サブフレームの Word 2 と Word 10 が `(D29 = 0, D30 = 0)` で終わるよう調整ビットを解決する. これにより全サブフレームの Word 1 入力 `(D29*, D30*)` は常に `(0, 0)` となり, 任意の `start_time` から前状態なしで連続生成できる.
- **BPSK 極性**: データビット `0 -> +1.0`, `1 -> -1.0` とする.

## Reference Validation

独立オラクルとして MRTKLIB を用いる (RTKLIB は使用しない). fixture 生成手順や検証ツールの配置は `../../implementation/runtime_binding.md` に従う.

このモデルが満たすべき受入不変条件は次である.

- 衛星時計誤差 $\Delta t_{\mathrm{sv}}$ は $T_{GD}$ を含まない形で MRTKLIB `eph2pos` と直接比較可能であること.
- 生成した LNAV SF1–5 の全ワードが MRTKLIB `decode_word` のパリティ検査を通過すること.
- SF1–3 を MRTKLIB `decode_frame` でデコードした結果が元 `LnavEphemeris` と 1 LSB 以内で一致すること.
- SF4–5 が `decode_word` を通過し, 意図しないアルマナック・電離層・UTC パラメータを書き換えないこと.
- 最終的な追尾・LNAV 復調・PVT が PocketSDR (`pocket_trk`) で成立すること.
