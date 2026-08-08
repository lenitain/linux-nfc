# AGENTS.md — linux-nfc 实现指南

> 本文件是给（重新）开始实现 linux-nfc 的 AI agent 的操作指南，来自同系列已完成的 `linux-pstore`、`apparmor-policy` 与 `linux-iio` 的实现复盘，并针对本项目的领域特化。它与 `DESIGN.md` 配合：DESIGN.md 讲"做什么、为什么"（背景/范围/止步点/已核实的内核事实 F1–F7/清单 A 核实记录/设计决策/交付清单），本文件讲"怎么做、别踩什么坑、本项目怎么验证"。**新会话必须先通读 DESIGN.md 全文（重点：背景、内核事实 F1–F7、清单 A 核实记录、设计决策 1–8、"重要修正"段、实现前核实结论），再读本文件。**
>
> **项目当前状态（2026-08-08）**：实现完成并已提交（`2e8759c`），质量门全绿，仓库卫生修完；doctest 覆盖率 100%（95/95 公开函数，67 可运行 + 28 真实内核 `no_run`）。**第二档（root docker 真内核）范围内验证通过：nfcsim 14 passed / 0 failed / 1 skipped；virtual NCI 10 passed / 0 failed / 1 info**（netlink 控制面 + NCI 核心状态机 + raw socket 数据面，无真机硬件，详见 `PLAN.md` §4.4 结论与 §6 行 6–9）。F2 已按真实内核修正：数据面 socket type=SOCK_SEQPACKET、RX 是 1 字节 NFC 头 + NCI 载荷（2 字节伪头只到 SOCK_RAW 嗅探）、`RF_INTF_ACTIVATED_NTF` 才完成激活请求。**⚠️ 范围内通过 ≠ 全库通过**：SE 命令、LLC/LLCP、target 模式（TM）完整激活、真实 RF 不在第二档能力内，第三档（真机硬件）之前不得宣称"已验证"。

## 1. 项目定位（一句话）

本系列 crate 都是 **Layer 2 机制层**：把某个 Linux 子系统/协议的正确性问题一次做对（编解码、嵌套属性、消息头、状态机、RAII、错误语义、容错降级），把偏好问题（事件循环、线程、策略、缓存）留给上层。linux-nfc 就是 Linux 内核 `CONFIG_NFC` 子系统的机制层：**netlink 控制面**（设备/target/SE/LLC/事件多播）+ **AF_NFC raw socket 数据面**（NCI 消息编解码 + RX 伪头）。核心红线：**机制层做完整（正确性问题不能甩给用户），政策层留白（不替用户做偏好决定）**。

## 2. 实现流程（按顺序，不要跳步）

1. **核实事实（最优先）**——DESIGN.md 的"内核事实"F1–F7 与「清单 A 核实记录」**已全部核实并带出处**（本机 `nfc.h`/`genetlink.h` 逐字 + 主线 `rawsock.c`/`nci.h`/`virtual_ncidev.c`/`nfcsim.c`/`netlink.c` 已核对），**直接用，不要重新调查**；若实现中发现与内核实际行为不符，**先改 DESIGN.md 的核实记录再动代码**（linux-pstore 教训：假设被内核源码推翻，返工一整段——本项目已经因为"NFC_CMD_NCI_*"假设被推翻而重写过一次范围）。
2. **开工即拿真实样例验证**——本机无 NFC 硬件，用**合成 fixture**：预期 netlink 字节序列（nlmsghdr/genlmsghdr/nlattr 全部字段）、合成 NCI 帧（全头变体 + 全状态码 + 边界长度 0/255/256）、合成 RX 伪头字节（全位组合）。**fixture 开工第一天就建**，覆盖 DESIGN.md「正确性要点」列出的每一条。
3. **在 `/tmp` 开发实现**——按 DESIGN.md 的模块划分，从 `src/nl.rs`（消息层）+ `src/nci.rs`（NCI 编解码，纯函数）起步，再 ctrl（家族/多播）→ rawsock（伪头）→ device，每个模块边写边补单元测试；不在正式目录里磨。
4. **集成测试**——happy path + **每个错误变体** + 容错降级；NCI `decode(encode(x))==x`；RX 伪头位解析；事件枚举降级；`SE_IO` 两条消息形状；`LLC_SDREQ` 嵌套属性。
5. **doc test 全覆盖**——每个公开 API 有可运行 doctest（合成数据/注入传输）；真实硬件用法用 `no_run` doctest + 可选 example。
6. **质量门全绿**——见第 5 节命令；特性矩阵（默认 + `--no-default-features`）都要绿。
7. **仓库卫生**——见第 4 节清单与"当前仓库待修项"（实现时必须一并修完，与 linux-iio 同款清单）。
8. **一次干净提交**——/tmp 开发全绿后，一次性写入正式目录并 commit；后续修改用 `--amend` 合并。
9. **对照 DESIGN.md 清单 A–E 最终审计**——逐项给出证据，不是"看起来没问题"。

## 3. 系列 crate 的复盘：没做好的事（别再犯）

### 3.1 事实核实与真实样例
- **内核事实核实太晚 / 假设被推翻**：linux-pstore 的文件名格式、压缩算法两项假设都被内核源码推翻。→ 本项目 F1–F7 与清单 A 已核，**不需要再查**；但实现中凡是对内核行为的推断，都要回到 DESIGN.md 核实记录对账。
- **真实语法验证太晚**：apparmor-policy 拿真实 profile 才测出漏掉的语法。→ 本项目没有真实设备，**合成帧 fixture 就是一切**：NCI 每种头/载荷、伪头每种位组合、每种 netlink 属性布局都要有 fixture。

### 3.2 解析器/编解码的细节坑（apparmor-policy 与 linux-ipvs 反复踩，全是真实 bug）
- **位域**：NCI 头 byte0 的 MT(位5–7)/PBF(位4)/GID(位0–4) 与 RX 伪头 byte1 的 direction(bit0)/payload_type(bit1–3)——**编码解码都要精确**，用 `decode(encode(x))==x` 大范围测（含 `payload.len()==0` 与 `==255` 边界、未知 MT/GID 值）。
- **对齐/填充**：nla 必须 `NLA_ALIGN`（4 字节）、嵌套带 `NLA_F_NESTED`、`NLA_HDRLEN`=4——与 linux-ipvs 同款坑；构造消息后**用预期字节单测逐字节断言**（含 padding 0）。
- **多部分消息**：dump（GET_DEVICE/GET_TARGET/GET_SE）的 `NLM_F_MULTI` + `NLMSG_DONE` + seq 匹配，别把 `NLMSG_DONE` 当数据。
- **命令/事件共用编号空间**：`enum nfc_commands` 0–30 里 9–14、20、22–25 是**事件**（多播下发），其余是命令——`NfcEvent` 映射别错。
- **可选属性容错**：target 属性是协议相关的，缺字段→`None`、未知字段→保留 raw，绝不整体失败。
- **补丁应用必须验证**：改代码后立即构建验证。
- **属性测试优先**：往返不变量（NCI 头、伪头、消息层构造→字节→解析）是最强抓手。

### 3.3 工程纪律（linux-iio 复盘）
- **fixture 第一**：所有"内核行为"都先在 fixture 里锁定，再写实现（先测后写）。SE_IO 的请求/回复两条消息、START_POLL 三种 API 的字节都要有 fixture。
- **传输注入边界**：netlink 与 AF_NFC socket 的 create/send/recv 全部抽成可注入边界；**成功路径与错误路径都要测**（linux-iio 的 ioctl 注入边界同款，别只测错误不测成功）。
- **测试助手别过度封装**：测试失败先最小化复现，别急着怀疑库本身。
- **逃生舱常驻**：`as_fd`/`send_raw`/`recv_raw`/NCI 原始字节——凡库没有建模的东西都留给逃生舱，别为此改公共 API 语义。

### 3.4 仓库卫生（用户逐条指出，一开始就要做；linux-iio 已全部踩过）
- `Cargo.lock` 不提交（库 crate），`.gitignore` 要有（`/target`、`/Cargo.lock`、编辑器杂项）。
- `DESIGN.md` 是过程文件：README 不引用、Cargo.toml 的 `include` 不含它。
- `LICENSE` 版权行用 `Copyright (c) 2026 linux-nfc contributors`（不是个人名），文本与同系列一致。
- `CHANGELOG.md`（Keep a Changelog）从一开始就要有，别等用户提醒。
- `Cargo.toml` 字段补全：`documentation`、`readme`、`authors`（`linux-nfc contributors`）、`include`（含 CHANGELOG 与 tests，**不含 DESIGN.md**）、`[lib]`；**description 修正为数据面走 AF_NFC raw socket（不是 "NCI over NETLINK_NFC"）**。
- CI 四 job（test 特性矩阵 / fmt / clippy / doc），`RUSTFLAGS="-D warnings"`。
- README 开头：标题 + 四个徽章链接（crates.io / docs.rs / License / CI，每个徽章一行），正文只写总览 + 一个主示例；`Cargo.toml` description 与 README 副标题保持精简一致。
- `.md` 格式：无意义硬换行一律去掉（段落/列表项各一行）；代码块、表格、标题、徽章等结构性换行必须保留。

## 4. linux-nfc 本项目要点（实现前必读）

### 4.1 本项目的核心难点与应对
1. **NCI 头位域编解码**（最容易错）：byte0=MT(位5–7)|PBF(位4)|GID(位0–4)（控制）/ConnID(位0–3)（数据）；byte1=OID/RFU；byte2=PLEN。`decode(encode(x))==x` 大范围测；未知 MT/GID 降级保留。
2. **RX 伪头**：`data[0]`=设备索引（0xFF=无设备）；`data[1]=(direction&0x01)|(payload_type<<1)`。方向 bit0、载荷类型 bit1–3（LLCP=0/NCI=1/HCI=2/DIGITAL=3/PROPRIETARY=4）。纯函数，合成字节测全位组合。
3. **netlink 消息层（linux-ipvs 同款）**：nlmsghdr/genlmsghdr/nlattr 纯函数编解码；`NLA_ALIGN`/`NLA_F_NESTED`；dump 的 `NLM_F_MULTI`/`NLMSG_DONE`；**预期字节单测逐字节断言**。
4. **家族解析 + 多播订阅**：GETFAMILY("nfc") → FAMILY_ID/VERSION/MCAST_GROUPS → "events" 组 id → `nl_groups = 1 << (id-1)` → bind。整条链可注入可测；"events" 组缺失要显式报错。
5. **START_POLL 三种语义**：`start_poll` 发 `NFC_ATTR_PROTOCOLS`（initiator，legacy 兼容，内核 selftest 同款）/`start_poll_target` 发 `NFC_ATTR_TM_PROTOCOLS`（target 监听，4.9+）/`start_poll_both` 两者；**至少一个非空**（内核 -EINVAL；已轮询 -EBUSY）。`ProtocolSet` 类型化保证。
6. **SE_IO 异步请求-应答**：发请求（SE_INDEX+SE_APDU）→ 等**另一条** cmd=NFC_CMD_SE_IO、seq 匹配的消息 → 取 SE_APDU 为响应。同步等待 + `try_recv` 逃生舱。
7. **事件多播**：非阻塞读（`EAGAIN`→空）；命令/事件共用 cmd 空间（9–14/20/22–25 是事件）；未知事件降级 `Unknown` 保留原文。
8. **LLC**：GET/SET_PARAMS（LTO/RW/MIUX；LTO link up 前设，否则 -EINPROGRESS）；SDREQ 嵌套 LLC_SDP（URI+SAP）→ SDRES 事件。
9. **ioctl/syscall 错误语义**：netlink 回复 `NLMSG_ERROR` 的 errno（EPERM/EINVAL/EINPROGRESS/EBUSY/ENODEV/ENETDOWN 等）与 socket 调用的 errno 全部类型化透传。

### 4.2 无硬件验证受限 → 测试策略（本机实测 + 半真机真实内核两档）
- 本机无 `/sys/class/nfc`、无 `/dev/nfc*`、无 NFC 硬件、无 root、无 sudo。**任何测试都不要依赖真实 NFC 内核交互**。
- **第一档（本机，无内核交互）**：netlink 消息层纯测（预期字节）、NCI 编解码纯测（合成帧）、RX 伪头解析纯测、netlink/raw socket 传输注入模拟成功/错误、多播订阅假组 id。CI 不碰内核。
- **第二档（真实内核 · 半真机，有 root 即可、无需真机硬件）**：本机内核已把两条互补路径编成模块——① **nfcsim**（`CONFIG_NFC_SIM=m`，数字栈）：加载即注册 nfc0/nfc1 一对设备，`start_poll`+`start_poll_target` 互发现 → 真实内核产生 `TARGETS_FOUND`/`TM_ACTIVATED`，还覆盖 NFC-DEP/LLC 与 debugfs `dropframe` 错误注入（**控制面 + target 模式**，见 DESIGN.md F7）；② **virtual NCI**（`CONFIG_NFC_VIRTUAL_NCI=m`）：open `/dev/virtual_nci` 注册真实 NCI 设备，write/read 模拟控制器收/发 NCI 帧，NCI 核心处理后的通知投给 raw socket（**控制面 + NCI 数据面**，见 DESIGN.md F6）。**netlink 控制面 + NCI 核心状态机 + raw socket 数据面无需真机硬件就能做真实内核级验证**（完整脚本见 `PLAN.md` §4（第二档））。本会话无 root，此档留给有 root 的机器。
- 真实设备验证留给有硬件的用户：`no_run` doctest + 可选 `examples/`（枚举设备、订阅事件、virtual_nci 冒烟）编译校验。
- 本机有 `/usr/include/linux/nfc.h`、`genetlink.h`、`netlink.h`（内核 7.1.5）——枚举值、位布局**已逐字核实**，实现时直接对照，不用联网。

### 4.3 止步点红线（本项目特有，写每个 API 前对照）
- **做**：netlink 控制面（设备/target/SE/LLC/事件）、AF_NFC raw socket 数据面、NCI 消息编解码、RX 伪头、错误类型化、`AsFd` + 原始收发逃生舱。
- **不做**：APDU/NDEF/LLCP/SNEP、卡模拟业务、libnfc 兼容、**NCI RF 流程编排**、NCI 载荷内部字段的逐字段解释（只保真透传）、vendor 命令语义、线程/异步。
- **逃生舱**：`as_fd`、`send_raw`/`recv_raw`（netlink）、`NciSocket` 的原始字节收发。
- **别做过头**：不要在 `start_poll` 里自动 activate target（那是应用流程）；不要在 drop 里隐式 dev_down/stop_poll；不要替用户决定事件循环；`se_io` 的超时策略留给上层（机制层给 `try_recv`）。

### 4.4 当前仓库待修项（实现时必须一并修完）
- README.md 引用了 DESIGN.md 且没有四个徽章 → 重写为"总览 + 一个主示例 + 四个徽章"。
- Cargo.toml 的 `include` 含 `DESIGN.md` → 移除；补 `documentation` 字段；**description 是过时的 "NCI over NETLINK_NFC" → 改为 "complete userspace mechanism layer for the Linux kernel NFC subsystem: generic netlink control plane (devices/targets/secure elements/events) plus AF_NFC raw-socket NCI data plane"**；`authors` 个人名 → `linux-nfc contributors`；补 `[features]`（default=["std"]，`std=["dep:libc"]`，`default-features=false` 零依赖可构建）。
- LICENSE 版权行是 `Copyright (c) 2026 lenitain` → 改为 `Copyright (c) 2026 linux-nfc contributors`。
- 缺 CHANGELOG.md、缺 `.github/workflows/ci.yml` → 新建（CHANGELOG 用 Keep a Changelog，[0.1.0] 列本次实现的所有能力）。
- 当前 0 个 commit、全部文件 untracked → 实现完一次性提交。
- src/lib.rs 是占位骨架 → 按 DESIGN.md 模块划分重写。
- `.gitignore` 只有 `/target` → 补 `/Cargo.lock`、编辑器杂项。

## 5. 仓库卫生清单（提交前逐项勾）

- [ ] `cargo fmt --all -- --check` 绿
- [ ] `cargo clippy --all-targets -- -D warnings` 绿
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` 绿（缺文档即红）
- [ ] `cargo test` 与 `cargo test --no-default-features` 都绿
- [ ] `#![warn(missing_docs)]` 常驻；每个公开 API 有可运行 doctest
- [ ] Cargo.toml：description/documentation/repository/readme/keywords/categories/authors/include/[lib]（include 含 CHANGELOG 与 tests，**不含 DESIGN.md**；description 不含 "NETLINK_NFC" 错误表述）
- [ ] CHANGELOG.md、LICENSE（contributors）、.gitignore（Cargo.lock 不提交）、CI 四 job
- [ ] README 开头有四个徽章链接（crates.io / docs.rs / License / CI，各一行）；正文只写总览 + 一个主示例；DESIGN.md 不进发布包、不被 README 引用
- [ ] .md 无意义硬换行已去除（段落/列表项各一行；代码块/表格/标题/徽章结构保留）
- [ ] 系统相关分支可测：消息层预期字节 fixture、NCI 合成帧、伪头位解析、netlink/socket 传输注入（linux-pstore 的 `open_inner` 教训）
- [ ] 特性矩阵进 CI（默认 + 无默认）

## 6. 止步点自检（写每个 API 前问自己）

1. 这个 API 是不是在替上层决定"它怎么跑"（循环/线程/时机/超时）？→ 是则不做（如 `se_io` 的等待超时策略留给上层，给 `try_recv`）。
2. 是否隐含了只适用部分场景的假设（"总是自动 discover"、"总是同步等回复"）？→ 是则做成可选/可插拔。
3. 上层必须付出代价才能绕过我（改源码 / 开 unsafe / 重新解析我吞掉的信息）？→ 是则留逃生舱（`as_fd` / `send_raw` / `recv_raw` / NCI 原始字节）。
4. 破坏性行为是否可能在用户不知情时发生？→ 是则改为显式（`dev_down`/`stop_poll`/`deactivate_target`/`disable_se` 都只显式调用）。

正面参照（已完成 crate 的做法）：
- 数据永远给原始字节/原文；解析失败的内容降级保留，绝不丢数据。
- 清除/删除/修改绝不隐式发生，只有显式调用才执行。
- 系统相关探测抽成可注入函数，让系统分支也能单测（本项目扩展到 netlink/socket 传输注入）。

## 7. 红线

- 机制层做完整：正确性问题不能甩给用户。
- 政策层留白：不做偏好决定（事件循环、线程模型、缓存策略、资源发现策略、RF 流程编排、超时策略、业务语义）。
- 数据不因"不识别"而丢失：未知事件/未知 NCI 命令/未知 target 属性降级保留，绝不整体失败。
- 解析阶段不展开、不吞信息：NCI 原始载荷可回溯；target 属性保留原文；未知属性保留 raw。
- 用往返不变量作为核心不变量：NCI `decode(encode(x))==x`；RX 伪头解析往返；消息层构造→字节→解析==原值。
- 零依赖可用：`default-features = false` 必须能构建；核心（netlink 层 + NCI 编解码）只用 `libc` + `std`。
- **本领域特有**：**NCI 走 AF_NFC raw socket，不走 netlink**（主线无 NFC_CMD_NCI_*）；RX 伪头（方向 bit0 / 载荷类型 bit1–3）必解析；NCI 头 3 字节位域（MT/PBF/GID/OID/PLEN）；多播 "events" 订阅用 `setsockopt(NETLINK_ADD_MEMBERSHIP, 组id)`（**不是** `bind(nl_groups)` 掩码——auto-bind 后的 socket 再 bind 会被 `-EINVAL`）；`START_POLL` initiator 用 `NFC_ATTR_PROTOCOLS`（legacy 兼容）、target 用 `NFC_ATTR_TM_PROTOCOLS`；`SE_IO` 异步请求-应答；命令/事件共用 cmd 空间；NCI 只编解码不编排流程；内核交互不回避——传输注入让成功/错误都能测；virtual NCI（F6）与 nfcsim（F7）是"无真机硬件也能真实内核验证"的两条互补路径。
