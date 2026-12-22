# Frame Model

この文書は coordinate frame, time scale, and geometry computation の責務を定義する.

この文書は static signal identity, provider boundary, waveform synthesis, output contract を再定義しない.

## Scope

frame model は, simulation 内の位置・速度・時刻をどの frame and time scale で表すかを定義する.

current scope では static receiver と broadcast ephemeris だけを扱う.
ただし, frame model は onboard receiver, LEO satellite, moving receiver を後から追加できる形を要求する.

frame model を参照するのは provider family と navigation data の内部である.
`SignalSpec`, `SignalBlockState`, and `WaveformSynthesizer` は coordinate を持たない.

## Canonical Frame

simulation 内部の canonical frame は地心慣性系とし, `Inertial` と呼ぶ.

次は `Inertial` で計算する.

- transmitter and receiver の position and velocity を geometry computation へ渡す表現
- light-time equation
- geometric range and range rate
- 将来の trajectory propagation and relativistic correction

`Inertial` の realization は `EarthOrientationSpec` が決める.
同じ run 内では 1 つの realization だけを使う.

## Boundary Frames

次の frame は boundary frame とする.
boundary frame の値は, 使用する場所で `Inertial` と相互変換する.

- `Ecef`: WGS84 地球固定系.
  broadcast ephemeris evaluation の出力, fixed receiver coordinate, 将来の environment model, and reference validation fixture に使う.
- local horizontal frame: elevation mask など receiver 周辺の向きの判定に使う.
- 将来の body frame and orbital frame: onboard receiver の attitude and antenna pattern に使う.

boundary frame の値を canonical frame の値として保存または加算しない.

## Frame-Tagged Values

position and velocity は frame を型で区別する.
異なる frame の値を暗黙に混ぜる演算を提供しない.

frame 間変換は Earth orientation の 1 か所に集約する.
provider, navigation data, and future environment model は独自の rotation を実装しない.

`klingsor-nav` の外で座標の数値から直接構築できるのは `Ecef` の値だけとする.
`Inertial` の値は Earth orientation の変換からだけ得る.

velocity は, その frame の軸に対する position の時間変化率とする.
したがって `Ecef` と `Inertial` の velocity 変換は, 軸の回転に加えて Earth rotation による項 $\boldsymbol{\omega} \times \mathbf{r}$ を含む.
基準 epoch でも, 同じ点の `Ecef` velocity と `Inertial` velocity はこの項だけ異なる.

## Earth Orientation

`EarthOrientationSpec` は `Ecef` と `Inertial` の変換 model を表す declarative specification である.

current scope の model は `RotationOnly` とする.

- `RotationOnly` は Earth rotation angle だけで `Ecef` と `Inertial` を変換する.
- 基準 epoch は scenario start time とし, 基準 epoch では `Inertial` と `Ecef` の軸が一致する.
- `RotationOnly` は Earth orientation parameter, precession, nutation, and polar motion を使わない.

`RotationOnly` の `Inertial` は ECEF-aligned quasi-inertial frame であり, GCRS ではない.
`Ecef` から変換して `Ecef` に戻す計算, つまり ground receiver と broadcast ephemeris の geometry では, この近似で十分である.

`RotationOnly` を選んだ run では, inertial-native input を受け付けない.
例えば TLE, TEME state, inertial numerical propagation の初期条件は validation error とする.
inertial-native input を扱うときは, IAU precession-nutation model and Earth orientation parameter を使う model を追加し, `Inertial` を GCRS として realize する.

使用する model は scenario に明示し, implementation は silent fallback をしない.

## Time Scales

scenario time の source of truth は GPST とし, `GpstTime` で表す.

TT, UT1 など他の time scale が必要な計算は, GPST から Earth orientation と同じ場所で導出する.
current scope の `RotationOnly` は GPST だけで Earth rotation angle を求めてよい.
この場合の Earth rotation rate は WGS84 の値とする.

GPST と UTC の変換は config normalization の責務であり, frame model の hot path に持ち込まない.

## Geometry Computation

geometry computation は `Inertial` で行う.

signal の reception time を基準に light-time equation を解き, transmission time の transmitter position を求める.
Earth rotation during signal propagation, つまり Sagnac effect は `Inertial` で計算することにより含まれる.
別の Sagnac correction term を追加しない.

light-time equation の解は幾何だけで決まる transmission time とし, satellite clock, $T_{GD}$, atmospheric delay を含めない.
解の残差は `1e-16 s` (約 30 nm) 以下とする.

geometric range は reception time の receiver position と transmission time の transmitter position の距離とする.
range rate は geometric range の reception time に対する微分とする.
この定義は `navigation_data_model.md` のブロック平均ドップラーと整合する.
視線方向の相対速度とは transmission time の進み方の分だけ異なり, その差は GNSS 衛星で数 mm/s に達する.

frame-tagged value は有限性を検査しない.
light-time equation を解く側が, 非有限の position and velocity, 一致する 2 点, 収束しない反復を明示的な error とする.

broadcast ephemeris に含まれる satellite clock correction and relativistic clock correction は navigation data の責務である.
receiver clock model は state model の provider assumption に従う.

## Reference Validation

MRTKLIB 由来の satellite position fixture は `Ecef` で比較する.
`Inertial` への変換前の値を比較対象とする.

geometric range and range rate は MRTKLIB の Sagnac correction を含む計算と比較してよい.
MRTKLIB の Sagnac correction は first-order approximation であるため, `geodist` の range との差は `0.5 mm` まで許容する.
range rate は, light-time equation を満たす `geodist` の range を reception time で中心差分した値と比較し, `1e-6 m/s` まで許容する.
MRTKLIB の single point positioning が Doppler 残差に使う range rate 式は基準にしない. この式の Earth rotation 項は `geodist` の微分と符号が逆である.
