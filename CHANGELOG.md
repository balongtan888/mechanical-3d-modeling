# Mechanical 3D Modeling 机械三维建模 — annotated changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.18.0] - 2027-01-02

### Added
- 新增 `Mesh::summary()` 与 `MeshSummary`：一次返回顶点/三角面/越界三角面计数、包围盒与尺寸、表面积、体积、水密性及边界/非流形边数；存在越界三角面时水密性为 false 且计入 `invalid_triangles`；新增单元测试。
- 新增 `Mesh::try_append(&Mesh)` 可失败合并：合并前校验源网格三角面索引与 u32 顶点总量上限，校验失败不修改原网格，成功后统一偏移索引并合并；新增单元测试。

## [0.17.0] - 2027-01-01

### Fixed
- OBJ 解析遇到顶点数少于 3 的面立即报错，不再静默丢弃畸形面并输出缺面网格；新增回归测试。
- PLY 解析要求首行 `ply` 魔数与 `format` 声明，修复非 PLY 文本或缺少格式头的畸形文件被当作空网格成功返回的问题；新增回归测试。

## [0.16.0] - 2026-12-30

### Fixed
- `BBox::diagonal` 改用 `hypot` 链式计算，修复大坐标（如 1e155）因分量平方溢出导致对角线为无穷大的问题；新增边界回归测试。
- STEP 长度单位识别改为解析字面量之外的 `SI_UNIT(prefix, .METRE.)` 调用参数，容忍前缀与单位周围任意空白，修复 `SI_UNIT( .MILLI., .METRE. )` 等多空格导出格式无法识别长度单位的问题；新增回归测试。

## [0.15.0] - 2026-12-30

### Fixed
- STL 解析的顶点焊接键把 `-0.0` 与 `+0.0` 规范化为同一键（ASCII f64 与二进制 f32 一致），修复同一几何顶点因符号零被拆成重复顶点、导致水密性检查出现幽灵边界边；新增 ASCII STL 符号零闭合四面体回归测试。
- 3MF 无 build item 时的回退对象选择改为按文档顺序遍历对象，修复 HashMap 随机迭代顺序导致解析结果不确定、甚至先选中无网格对象直接报错的问题；新增无 build 多对象顺序稳定性回归测试。

## [0.14.0] - 2026-12-29

### Fixed
- 网格水密性检查跳过越界或重复索引的退化三角形，不再为无效面制造幽灵边，修复损坏网格被误判为非闭合或多重非流形；扩展回归测试。
- STEP 单位统计修复 `CONVERSION_BASED_UNIT('INCH'/'FOOT'/'YARD')` 因在字符串字面量外查找而永不识别的问题，并忽略注释或字符串中的伪声明；新增回归测试。

## [0.13.0] - 2026-12-29

### Fixed
- 体积、质心与质量属性计算改以网格局部参考点为原点平移后再积分，修复远离世界原点的零件因大数相消导致体积、质心与转动惯量严重失真；新增长距离平移回归测试。

## [0.12.0] - 2026-12-29

### Fixed
- 包围盒中心点计算改用防溢出的中点公式，修复同号超大有限坐标相加溢出导致中心为无穷大的问题；新增边界回归测试。
- STL 写出法线先按边向量最大绝对值缩放再叉积归一化，修复极大或极小有限坐标下法线溢出为 NaN 或下溢为零向量；二进制 STL 写出前校验坐标可有限表示为 f32，拒绝写出无穷大坐标；新增回归测试。

## [0.11.0] - 2026-12-29

### Fixed
- STEP 普查的节区、HEADER 实体与单位探测改为跳过字符串字面量与 `/* ... */` 注释并检查关键词边界：注释或文件描述中出现 `HEADER;`、`DATA;`、`ENDSEC;`、`FILE_NAME(` 或单位文本时不再截断数据区、误解析头字段或误判长度单位；新增回归测试。
- 单位识别仅匹配字面量之外的真实 STEP 单位声明，产品名或注释中出现的 `SI_UNIT(...)` 不再触发误判。

## [0.10.0] - 2026-12-29

### Fixed
- 格式探测的 ASCII STL/OBJ 文本试读改用 UTF-8 有损解码，修复前 512/1024 字节截断落在多字节字符中间时把合法文件判为未知格式的问题；OBJ 指令识别改为按空白分词；二进制 STL 不再仅因 80 字节头以 `solid` 开头就拒绝，只要字节长度精确匹配即可识别；新增格式探测回归测试。
- 3MF 解析在应用单位缩放与变换矩阵后校验每个输出顶点坐标均为有限数，变换乘法溢出产生 Inf/NaN 时直接报错，不再输出非法网格；新增非有限变换顶点回归测试。

## [0.9.0] - 2026-12-29

### Fixed
- 网格写出前统一校验顶点坐标有限性与三角形索引范围；`write_mesh_as` 与 `write_3mf` 遇到 NaN/Inf 顶点或越界索引时返回错误且不创建目标文件，不再静默写出零顶点或非有限数据；新增写出拒绝回归测试。

## [0.8.0] - 2026-12-29

### Fixed
- `BBox::from_points` 显式拒绝任意轴上的 NaN/Inf 点（不再只检查第 0 轴，也不再把 NaN 点静默跳过）；空输入返回 `None`。
- `Mesh` 计算面积、体积、质心与质量属性时跳过越界顶点索引的三角形，不再将坏索引当作原点参与计算。
- `Mesh::mass_properties` 先按 signed volume 归一化三角形方向，修复反向（inside-out）网格惯性张量为负/错误的问题；补充非有限包围盒、越界三角形和反向网格回归测试。

## [0.7.0] - 2026-12-29

### Fixed
- STL（ASCII/二进制）、OBJ、PLY、3MF 解析拒绝 NaN/Inf 等非有限坐标与变换，避免后续法线、包围盒与体积计算被污染；补充回归测试。
- PLY 解析对截断的顶点/面数据返回错误而非静默输出半截网格；不再按不可信头部计数直接预分配巨大向量，并限制单行面索引的初始分配，避免恶意文件触发内存耗尽；补充回归测试。

## [0.6.0] - 2026-12-29

### Fixed
- 3MF 解析校验三角形引用的顶点索引必须在当前对象顶点范围内并检查全局索引溢出，补充越界 3MF 回归测试。

### Changed
- `write_3mf` 改用 `write!`/`writeln!` 直接写入模型字符串，移除每个顶点、三角形的 `format!` 临时字符串分配。

## [0.5.0] - 2026-12-29

### Fixed
- OBJ 顶点坐标解析不再把非法数字静默当作 0.0，改为返回带行号的错误。
- PLY ASCII 解析严格校验顶点坐标以及面索引数量与范围，拒绝负数回绕与越界索引；补充非法输入回归测试。

## [0.4.0] - 2026-12-29

### Changed
- `step_census` 内部实体计数改用 HashMap，循环结束后一次性转为排序 BTreeMap。
- OBJ 顶点解析去掉每行临时 Vec；ASCII STL/OBJ/PLY 写出使用 `write!` 与容量预估，减少中间字符串分配。

### Fixed
- `call_args` 跳过 `/* ... */` 注释，避免注释内括号/逗号破坏参数切分；补充注释与字符串逗号回归测试。

## [0.3.0] - 2026-12-28

### Changed

- `step_census`: count entities in-place before allocating a name key, so repeated entity occurrences no longer allocate a `String` per line; major reduction in allocations on large STEP files.

### Fixed

- `mesh_io`: STL ASCII/binary detection now checks the exact binary length (`84 + 50 * n`) first and decodes only a 512-byte header with lossy UTF-8, fixing misclassification of ASCII STL files whose Chinese `solid` name is cut mid-character.
- Binary STL reader preallocates dedup/vertex buffers from the triangle count.

## [0.2.1] - 2026-12-28

### Changed

- Project renamed to **机械三维建模 / Mechanical 3D Modeling**; CLI binary renamed to `mechanical3d`, crates renamed to `mechanical3d-core`, `mechanical3d-cad`, `mechanical3d-cli`, and all crate metadata, install scripts, MCP server identity, STL/STEP headers and documentation updated to match.
- Repository URL updated to `https://github.com/balongtan888/mechanical-3d-modeling`; version bumped to 0.2.1.

## [0.2.0] - 2026-12-28

### Added

- Recipe pattern operations: `pattern_linear` (`count`, `offset`) and
  `pattern_polar` (`center`, `axis`, `count`, `total_angle_deg` default 360)
  that union repeated copies for hole rows and bolt circles. New example
  `examples/pattern_flange.json`; recipe schema updated.
- Unit tests for linear / polar pattern volume, bounding boxes, partial sweeps
  and validation.

### Changed

- License switched to **MIT + NO CLAUDE License (MITNC-1.0)**
  (`LicenseRef-MITNC-1.0`): source-available, not OSI-approved and not a
  non-commercial license; Anthropic / Claude and related Excluded Parties
  receive no license. `Cargo.toml` now uses `license-file = "LICENSE"`.
- Added `CODE_OF_CONDUCT.md`; README / fixtures notes updated accordingly.
- Added issue templates, PR template, Dependabot config, README badges and
  repository metadata; version bumped to 0.2.0.

## [0.1.0] - 2026-12-27

First public release: the "AI 时代的机械三维建模看图王".

### Changed

- Project display name set to **机械三维建模 / Mechanical 3D Modeling** (Chinese / English).

### Fixed

- Format detection no longer mistakes binary SolidWorks / CATIA / NX files for
  STL: binary STL sniffing now requires `file_size == 84 + 50 * triangles` and
  is skipped for native CAD extensions (fixes `inspect` on `.SLDPRT`).

### Added

- **CLI `mechanical3d`** with subcommands:
  - `inspect` — format, STEP header & entity census, topology counts, surface
    kinds, cylinder diameters (hole table), per-body volumes, bbox, diagnostics
  - `measure` — exact B-rep volume / area / bbox / per-body mass & centroid, or
    mesh mass properties for STL/OBJ/PLY/3MF
  - `convert` / `mesh` — B-rep → STEP / IGES / STL / OBJ / PLY / 3MF; mesh ↔ mesh
  - `compare` — revision diff (volume/area/bbox deltas, body-level diff, verdict)
  - `create` — parametric CSG modeling from a JSON recipe, exact STEP export
  - `formats` — capability table
  - `recipe schema|example`, `version`
  - `mcp` — MCP stdio server
- **MCP server** (`mechanical3d mcp`) with 8 tools: `list_formats`, `inspect_model`,
  `measure_model`, `mesh_model`, `convert_model`, `compare_models`,
  `create_model`, `get_recipe_schema`.
- **Native CAD decoding** via pure-Rust `cadmpeg` codecs:
  - SolidWorks `.sldprt` / `.sldasm` (L4)
  - CATIA V5 `.CATPart` / `.CATProduct` (L3)
  - Siemens NX `.prt` (L3)
  - STEP Part 21 (L8), IGES (L9)
- **Mesh I/O** in `mechanical3d-core`: binary + ASCII STL, OBJ, ASCII PLY, 3MF
  (with build transforms and unit conversion).
- **STEP census**: lightweight Part 21 entity/header parser, cylinder-diameter
  histogram, product names, assembly links, length unit.
- **Parametric modeling** on the `cad-kernel` kernel: `box`, `cylinder`,
  `cone`, `sphere`, `torus`, `square_prism`, `union` / `cut` / `intersect`,
  `round` (fillet), `translate`, `rotate`; exports exact STEP and meshes.
- **Gear modeling**: `gear` recipe node — full-depth involute spur gear
  (module, teeth, pressure angle, thickness, optional bore) sampled from the
  involute equation and extruded to exact B-rep; example `examples/gear_spur.json`.
- **Docs**: README (中文), README_EN, architecture, formats, recipe reference,
  MCP guide, roadmap, prior-art notes on the 15-repo AI mechanical stack.
- **CI** workflow for Linux/macOS/Windows: fmt, clippy, test, build.

[0.1.0]: https://github.com/balongtan888/mechanical-3d-modeling/releases/tag/v0.1.0
