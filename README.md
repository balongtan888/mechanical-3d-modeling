# Mechanical 3D Modeling

[![CI](https://github.com/balongtan888/mechanical-3d-modeling/actions/workflows/ci.yml/badge.svg)](https://github.com/balongtan888/mechanical-3d-modeling/actions/workflows/ci.yml)
[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.89%2B-orange.svg)](https://www.rust-lang.org/)

> 机械三维建模 · Mechanical 3D Modeling — 纯 Rust 写的 AI 原生机械三维 CAD：免装 UG/SolidWorks/CATIA 直接看模、量模、转模，还能用 JSON 配方精确建模并导出 STEP。

**Mechanical 3D Modeling（机械三维建模）** 是一个面向 AI 时代的机械三维建模工具链：一个二进制（`mechanical3d`）同时提供 **命令行 CLI** 和 **MCP stdio 服务**，让 ChatGPT / 豆包 / DeepSeek 等 AI 助手可以直接读机械图纸、量尺寸、做参数化建模、自检结果。

## 它解决什么问题

- **不装商业软件也能看模**：原生解码 `.sldprt` / `.sldasm`（SolidWorks）、`.CATPart` / `.CATProduct`（CATIA V5）、`.prt`（Siemens NX）、`.step` / `.stp`、`.igs` / `.iges`，以及 STL/OBJ/PLY/3MF 网格。
- **量得准**：基于 B-rep 的精确体积、表面积、包围盒、质心、分体质量；孔表（圆柱直径直方图）；STEP 头部与实体统计。
- **能建模**：JSON recipe → 精确 B-rep → STEP。支持 box / cylinder / cone / sphere / torus / square_prism / **渐开线直齿圆柱齿轮 `gear`**，以及 union / cut / intersect / round（圆角）/ translate / rotate / **线性阵列 `pattern_linear`** / **圆周阵列 `pattern_polar`**。
- **给 AI 用**：MCP 8 个工具（inspect / measure / mesh / convert / compare / create / list_formats / get_recipe_schema），AI 可以“建模 → 测量 → 校验 → 再改”闭环自检。
- **全程纯 Rust**：无 OpenCASCADE、无 Python、无原生动态库，单文件可执行，跨 Linux / macOS / Windows。

## 安装

预编译包（从 GitHub Releases 下载后解压，把 `mechanical3d` 放进 PATH）：

```bash
# Linux / macOS 一键安装
curl -fsSL https://raw.githubusercontent.com/balongtan888/mechanical-3d-modeling/main/install.sh | bash
```

```powershell
# Windows 一键安装（PowerShell）
irm https://raw.githubusercontent.com/balongtan888/mechanical-3d-modeling/main/install.ps1 | iex
```

自行编译（需要 Rust 1.85+）：

```bash
git clone https://github.com/balongtan888/mechanical-3d-modeling.git
cd mechanical3d-cad
cargo build --release
./target/release/mechanical3d version
```

## 快速上手

```bash
# 1. 看格式能力表
mechanical3d formats

# 2. 看一个 SolidWorks 零件：拓扑、孔表、包围盒、诊断
mechanical3d inspect tests/fixtures/plane_front_blind.SLDPRT

# 3. 精确测量（默认钢密度 7.85 g/cm³）
mechanical3d measure parts/plate.step --density 2.70

# 4. 转格式：STEP → STL / OBJ / PLY / 3MF
mechanical3d mesh parts/plate.step -o out/plate.stl --chord 0.05 --angle 0.3

# 5. 两版图纸对比
mechanical3d compare plate_v1.step plate_v2.step

# 6. 参数化建模：内置示例安装板，或自己的 JSON 配方
mechanical3d create --example -o out/mounting_plate.step --mesh out/mounting_plate.stl
mechanical3d create --recipe examples/gear_spur.json -o out/gear.step
mechanical3d create --recipe examples/pattern_flange.json -o out/flange.step

# 7. 启动 MCP 服务（供 AI 客户端调用）
mechanical3d mcp
```

内置示例 `mounting_plate`：100×60×12 mm 安装板 + Ø36×10 凸台 + Ø16 通孔 + 4×Ø9 安装孔。

### 齿轮配方示例

`examples/gear_spur.json`：模数 2、20 齿、压力角 20°、厚 12 mm、中心孔 Ø16 的标准渐开线直齿圆柱齿轮（分度圆 Ø40）。齿形按渐开线方程逐点采样生成精确轮廓，直接拉伸成 B-rep 并写 STEP：

```json
{
  "name": "spur_gear_m2_z20",
  "unit": "mm",
  "density_g_cm3": 7.85,
  "solid": {
    "op": "gear",
    "center": [0, 0, 0],
    "axis": [0, 0, 1],
    "module": 2.0,
    "teeth": 20,
    "thickness": 12.0,
    "pressure_angle_deg": 20.0,
    "bore_radius": 8.0
  }
}
```

`gear` 节点字段：`center` 齿轮底面圆心、`axis` 拉伸轴、`module` 模数（分度圆直径 = module × teeth）、`teeth` 齿数（5–400）、`thickness` 齿宽、`pressure_angle_deg` 压力角（默认 20，允许 14–35）、`bore_radius` 可选中心孔半径（须小于齿根圆半径）。全齿高制：齿顶高 = 1.0m，齿根高 = 1.25m，无变位。

完整配方文档见 [docs/recipe.md](docs/recipe.md)。

## 支持格式（v0.1）

| 格式 | 扩展名 | 读 | 写 | 引擎 |
| --- | --- | --- | --- | --- |
| STEP AP203/AP214/AP242 | `.step` `.stp` `.p21` | ✓ | ✓ | cadmpeg |
| IGES 5.3 | `.igs` `.iges` | ✓ | ✓ | cadmpeg |
| SolidWorks 零件/装配 | `.sldprt` `.sldasm` | ✓ | – | cadmpeg |
| CATIA V5 零件/产品 | `.CATPart` `.CATProduct` | ✓ | – | cadmpeg |
| Siemens NX 零件 | `.prt` | ✓ | – | cadmpeg |
| STL（二进制/ASCII） | `.stl` | ✓ | ✓ | mechanical3d-core |
| OBJ | `.obj` | ✓ | ✓ | mechanical3d-core |
| PLY（ASCII） | `.ply` | ✓ | ✓ | mechanical3d-core |
| 3MF | `.3mf` | ✓ | ✓ | mechanical3d-core |

各格式解码等级与细节见 [docs/formats.md](docs/formats.md)。

## MCP：让 AI 直接开机床

`mechanical3d mcp` 是一个 stdio JSON-RPC MCP 服务器，协议版本支持 2024-11-05 / 2025-03-26 / 2025-06-18。

在支持 MCP 的客户端（Cursor、Cline、豆包工作台等）中注册：

```json
{
  "mcpServers": {
    "mechanical3d-cad": {
      "command": "mechanical3d",
      "args": ["mcp"]
    }
  }
}
```

工具清单：`list_formats`、`inspect_model`、`measure_model`、`mesh_model`、`convert_model`、`compare_models`、`create_model`、`get_recipe_schema`。详见 [docs/mcp.md](docs/mcp.md)。

## 设计思路与借鉴

本项目的方向参考了 X 上 @mrzzaro 整理的「15 个让 AI 当机械工程助理的开源仓库」清单（[原帖](https://x.com/mrzzaro/status/2136871627098923057)），包括 CadQuery / build123d / build123d 齿轮库 cq_gears / py_gearworks / freecad.gears 的参数化齿轮思路、SolidCraft 的 Rust 参数化引擎 + MCP、OpenMill 的纯 Rust 原生路线、Three.js 的金属机械呈现，以及 CalculiX 的 FEA 交接方向。逐项借鉴点与落地状态见 [docs/prior-art.md](docs/prior-art.md)。

## 项目结构

```
crates/
  mechanical3d-core/   格式识别、网格 I/O（STL/OBJ/PLY/3MF）、STEP Part 21 结构分析
  mechanical3d-cad/    cadmpeg 解码、测量、网格化、对比、导出、JSON recipe 建模
  mechanical3d-cli/    mechanical3d 命令行 + MCP stdio 服务
docs/              架构、格式、配方、MCP、路线图、借鉴清单
examples/          示例配方（cube / flange / pattern_flange / gear_spur）
scripts/           测试脚本（MCP 冒烟、样例生成）
tests/fixtures/    测试样例（STEP 文本样例 + 从 cadmpeg 语料库拉取的 SLDPRT）
```

## 路线图

v0.1 已实现：看图、测量、转格式、对比、参数化 CSG + 直齿齿轮建模、MCP 服务。
v0.2 迭代中（当前）：已加入线性阵列 `pattern_linear` 与圆周阵列 `pattern_polar`（支持螺栓孔圈、直线孔排，见 `examples/pattern_flange.json`）；下一步为孔特征（沉头/沉孔）、倒角/抽壳、参数表达式、GLB 导出、更省 token 的 `inspect --brief`。
完整路线见 [docs/roadmap.md](docs/roadmap.md)。

## 许可

采用 [MIT + NO CLAUDE License（MITNC-1.0）](LICENSE) —— MIT 风格授权，明确排除 Anthropic / Claude 及相关主体；属于源码可用（Source Available）协议，**不是 OSI 标准开源许可证**，也**不是 Non-Commercial 非商业协议**。测试样例 `plane_front_blind.SLDPRT` 来自 cadmpeg 语料库（CC0，作者 Timothy Zalusky）；`box.stp` 来自 Alibre 样例（CC0）。

## 致谢

- [cadmpeg](https://github.com/cadmpeg/cadmpeg)：纯 Rust 的 SolidWorks / CATIA / NX / STEP / IGES 原生解码与写出
- [cad-kernel](https://crates.io/crates/cad-kernel)：纯 Rust B-rep 建模内核
- [卖鱼佬 CAD](https://github.com/daugf2527/maiyulao-cad)：纯 Rust + MCP + CLI 产品形态的灵感来源