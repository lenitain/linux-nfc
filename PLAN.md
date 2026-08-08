# linux-nfc 实施与验证计划（PLAN.md）

> 定位：本文件是**新 agent 会话一次性完成生产级实现的执行计划**，分两大部分——**第一部分（§0–§2）是开发实施计划**：按模块、按阶段（P0–P12，每个阶段只做一件事）、按什么顺序、每个模块的 fixture/测试/完成判据、质量门与仓库卫生，全部做完整即可提交；**第二部分（§3–§8）是验证计划**：分三档——本机合成 fixture + 注入（实现时就要全绿）→ **真实内核验证（半真机 · 无真机硬件 · 需 root：nfcsim 控制面 / virtual NCI 数据面，两条互补路径）** → 真机硬件验证（留给有硬件的用户）。拿到验证环境后按 §4/§5 逐项执行，并在 §7 对照表打勾。
>
> 与 DESIGN.md / AGENTS.md 的关系：DESIGN.md 定义"做什么、为什么"（事实 F1–F7、清单 A 核实记录、API 草案、止步点）；AGENTS.md 定义"怎么做、别踩什么坑、质量门命令"；本文件定义"**按什么顺序做完、每步怎么验收**"。三份文档互指，新会话先通读 DESIGN.md → AGENTS.md → 本文件。

---

# 第一部分 · 开发实施计划（一次性完成生产级实现）

> **实施状态（2026-08-08）**：P0–P11 已完成——实现全部落地、质量门全绿（fmt/clippy/doc/test 双特性矩阵）、仓库卫生修完、单次提交 `2e8759c` 完成。P12 本机部分 = 第一档（§3）全绿 + examples 编译通过，已在 §6 打勾；**第二档（nfcsim + virtual NCI，root docker 真内核）范围内验证通过**（§4.4 结论 + §6 行 6–9，2026-08-08；SE/LLC/TM/真实 RF 不在第二档能力内，见 §4.4 已知限制）；第三档（真机）标注"待验证"。

## 0. 环境与前置

- 本机（开发机）：无 NFC 硬件、无 root、无 sudo、无 `/sys/class/nfc`、无 `/dev/nfc*`。**所有测试不得依赖真实 NFC 内核交互**。
- 本机有 `/usr/include/linux/nfc.h`、`genetlink.h`、`netlink.h`（内核 7.1.5）——实现时直接对照，不用联网。
- **半真机模块已就位**：本机内核 `CONFIG_NFC_SIM=m`（`nfcsim.ko`）与 `CONFIG_NFC_VIRTUAL_NCI=m`（`virtual_ncidev.ko`）均已编译成模块——**有 root 即可 `modprobe` 跑第二档**（本会话无 root，只能 `modprobe -n -v` 干跑验证依赖链）。
- 仓库现状：0 commit、全 untracked；`src/lib.rs` 占位骨架；DESIGN.md/AGENTS.md 已定稿（F1–F7 与清单 A 已核实）。
- 开发路径：在 `/tmp` 下建 crate 开发（`/tmp/linux-nfc-dev`），全部绿后再一次性写入正式目录 `/home/lenitain/.projects/linux-nfc` 并 commit（后续修改 `--amend`）。
- 目标产物：crate `linux-nfc`，零依赖核心（`default-features=false` 可构建），模块 `nl` / `ctrl` / `device` / `rawsock` / `nci` / `error`，公开 API 见 DESIGN.md「API 草案」。

## 1. 阶段计划（P0–P12，每个阶段只做一件事，做完即过出口，不许跳步）

> 设计原则：**一个阶段只做一件事**——fixture、每个模块、每类测试、质量门、仓库卫生、提交各占一个独立 P 阶段，避免单阶段塞太多事情做不完、做不细。每个阶段都有明确「出口」判据，不满足不许进下一阶段。

### P0 — fixture 先行（开工第一件事）

**目标**：把内核行为的每一个字节用 fixture 锁死，作为后续所有阶段的"预期"依据。

- `tests/fixtures/`（或 `src/**/tests` 内嵌）：覆盖 DESIGN.md「正确性要点」的每一条。
- netlink 消息层 fixture：
  - nlmsghdr（len/type/flags/seq/pid）+ genlmsghdr（cmd/version/reserved）+ nlattr（nla_len/nla_type，含 `NLA_F_NESTED` 与 padding）的**预期字节序列**（含 0 padding），每条手工算好字节数。
  - 家族解析回复（GETFAMILY 应答）：FAMILY_ID/VERSION/MCAST_GROUPS 嵌套（含 "events" 组与一个假组）。
  - dump 回复：`NLM_F_MULTI` 两条数据 + `NLMSG_DONE`。
  - `NLMSG_ERROR` 回复（errno 透传）。
- NCI 编解码 fixture：
  - 头变体：控制头（MT=CMD/RSP/NTF × PBF × GID 0/1/2/f × OID 边界 0x00/0xff）× 数据头（MT=DATA × ConnID 0x0/0xf）。
  - 载荷长度边界：0、1、255、**256（应拒绝：PLEN 是 u8，超 255 截断或报错——按内核 NCI_MAX_PAYLOAD_SIZE=255 显式报错）**。
  - 状态码全值（0x00–0x0a、0xa0–0xa2、0xb0–0xb2、0xc0–0xc3、未知值保留）。
- RX 伪头 fixture：`device_index`（0x00/0x42/0xff）× `direction`（0/1）× `payload_type`（0–4）× 保留位（bit4–7 置 1 应忽略或保留）。

**P0 出口**：fixture 覆盖「正确性要点」每一条且可被后续阶段引用（编译通过）。

### P1 — `src/nl.rs`（generic netlink 消息层，纯函数）

**目标**：消息层纯函数做对，fixture 逐字节锁定。

- 公开项（内部类型可私有，最终公开面以 DESIGN.md 为准）：
  - `nlmsghdr` 编解码、`genlmsghdr` 编解码、`nlattr` 编解码（对齐 `NLA_ALIGN`=4、嵌套 `NLA_F_NESTED`）。
  - `NlBuilder`/`NlParser` 或等价构造器/解析器：构造命令消息、解析回复（含多消息 dump 遍历、`NLMSG_ERROR` → errno）。

**P1 出口**：所有 netlink fixture 预期字节单测逐字节断言通过；`构造→字节→解析==原值` 往返通过；`NLMSG_ERROR` 正确映射 errno。

### P2 — `src/nci.rs`（NCI 编解码，纯函数，零依赖）

**目标**：NCI 头位域编解码做对，`decode(encode(x))==x` 全变体。

- `NciMsgType`（Data/Command/Response/Notification）、`Pbf`（Last/Cont）、`NciMessage{msg_type,pbf,gid,oid,payload}`、`NciStatus`（全枚举值 + 未知保留 u8）、类型化构造器（`core_reset`/`core_init`/`rf_discover`/`rf_discover_select`/`rf_deactivate` 等，见 DESIGN.md F4）。
- `encode`：3 字节头（byte0=MT<<5|PBF<<4|GID，byte1=OID，byte2=PLEN）+ payload；载荷 >255 显式报错。
- `decode`：字节 → 头位域 + payload；**未知 MT/GID 降级保留原文不失败**；不足 3 字节显式报错。

**P2 出口**：`decode(encode(x))==x` 对全部 fixture 变体通过（含边界）；未知值降级不 panic；`--no-default-features` 可构建。

### P3 — `src/error.rs`（类型化错误）

**目标**：所有错误类型化，字段/Display/source 完整，errno 映射可测。

- `NfcError`：`Io`（errno 透传 + raw_os_error）、`Netlink`（NLMSG_ERROR 的 errno）、`FamilyNotFound`、`MulticastGroupNotFound(String)`、`MalformedMessage`、`NoSuchDevice`、`NoSuchTarget`、`InProgress`（LLC LTO 场景）、`Busy`、`PermissionDenied`、`Unsupported` 等（**超时不进机制层**——`se_io` 等回复的超时是上层策略，见 P5）；每个变体字段有文档；`Display`/`Error::source` 完整。
- `NciError`：`InvalidHeader`、`PayloadTooLong`、`Status(NciStatus)`、`UnknownPayloadType` 等。
- **注意**：`se_io` 的"等回复"是否设超时是**上层策略**——机制层提供 `try_recv`（非阻塞）+ `recv_raw`，不做隐式超时。

**P3 出口**：错误类型每个变体字段有文档；`Display`/`Error::source` 链完整；errno→变体映射有单测。

### P4 — `src/device.rs`（设备/target/SE/LLC/事件类型）

**目标**：控制面用到的类型全部定义好，容错与降级在此落地。

- `NfcDevice`、`ProtocolSet`（`empty`/`contains`/`iter`/`from_bits_truncate`/`Display`）、`NfcTarget`（可选属性 → `Option`，未知属性保留 raw）、`LlcParams{lto,rw,miux}`、`SecureElement`、`NfcEvent` 枚举（含 `LlcSdres`、`Unknown` 保留原文）、`RxTx`/`PayloadType`/`CommMode` 等。
- 事件映射：cmd 9–14/20/22–25 → 对应事件变体；未知 cmd → `Unknown`。

**P4 出口**：全事件形状合成消息解析通过；target 全属性/缺属性/未知属性容错；`ProtocolSet` 位掩码正确。

### P5 — `src/ctrl.rs`（控制面：家族解析 + 多播订阅 + 命令/事件）

**目标**：`Nfc` 全部控制面命令做对，注入边界让成功/错误都可测。

- `NetlinkTransport` trait（或等价注入边界）：`socket()`/`send()`/`recv()`——默认实现用 `libc` 的 `socket(AF_NETLINK, SOCK_RAW, NETLINK_GENERIC)`；测试注入假实现（成功 + 各错误）。
- `Nfc::new()`：建 socket → GETFAMILY("nfc") → 解析 FAMILY_ID/VERSION/MCAST_GROUPS → 找 "events" 组 id（缺失 → `MulticastGroupNotFound`）→ `bind`（`nl_groups = 1 << (id-1)`）。
- 命令方法（见 DESIGN.md API 草案）：`devices`/`dev_up`/`dev_down`/`start_poll`×3/`stop_poll`/`targets`/`activate_target`/`deactivate_target`/`llc_get_params`/`llc_set_params`/`llc_sdreq`/`enable_se`/`disable_se`/`secure_elements`/`se_io`/`events`/`send_raw`/`recv_raw`/`as_fd`。
- **关键实现细节（已核实，必须按此实现）**：
  - `START_POLL` 三种语义（**DESIGN.md 清单 A 第 1 项已核实**）：`start_poll`（initiator）发 `NFC_ATTR_PROTOCOLS`（legacy，全内核版本兼容，内核 selftest 同款）、`start_poll_target`（target 监听）发 `NFC_ATTR_TM_PROTOCOLS`（4.9+）、`start_poll_both` 同时发两者；**至少一个非空**（内核 -EINVAL；已轮询 -EBUSY；无 op -ENOTSUPP）。
  - `SE_IO`（清单 A 第 2 项）：请求 = DEVICE_INDEX+SE_INDEX+SE_APDU；**回复是另一条消息**（cmd=NFC_CMD_SE_IO、seq 匹配）——`se_io()` 发请求后在同一 socket 收消息直到 seq 匹配（或 `try_se_io` 单次尝试）。
  - `LLC_SDREQ`（清单 A 第 3 项）：`NFC_ATTR_LLC_SDP` 嵌套，子属性 `{NFC_SDP_ATTR_URI(string), NFC_SDP_ATTR_SAP(u8)}`。
  - dump（devices/targets/secure_elements）：`NLM_F_DUMP` + 遍历 `NLM_F_MULTI` + `NLMSG_DONE`。
- **fixture/测试**：传输注入返回假回复，逐命令验证**请求字节**与**回复解析**；每个错误变体（家族不存在/EPERM/EINVAL/ENODEV/EINPROGRESS/EBUSY）注入验证。

**P5 出口**：控制面全部命令的请求字节 fixture 通过；注入边界测成功 + 每个错误变体；`events()` 非阻塞（EAGAIN→空）注入验证。

### P6 — `src/rawsock.rs`（数据面：AF_NFC raw socket + 伪头）

**目标**：`NciSocket` 的 socket 生命周期、bind/connect 语义、纯 NCI 收发、RX 伪头解析。

- `RawSocketTransport` trait（注入边界）：`socket(AF_NFC, SOCK_RAW|SOCK_SEQPACKET, NFC_SOCKPROTO_RAW)`/`bind(sockaddr_nfc)`/`connect`/`send`/`recv`。
- `NciSocket::open(dev,target,protocol)`：socket + `bind`（sockaddr_nfc native 序 u32）。
- `connect()`：`connect` → SS_CONNECTED（send 前提，文档写明）。
- `send(&NciMessage)`：encode → 纯 NCI 字节 send（无伪头）。
- `recv()` → `RawFrame{device_index, direction, payload_type, data}`：剥 2 字节伪头，解析 bit0 方向 / bit1–3 载荷类型（LLCP=0/NCI=1/HCI=2/DIGITAL=3/PROPRIETARY=4）。
- `recv_nci()`：payload_type==NCI 时继续 NCI 头解析；非 NCI → 显式错误（`UnknownPayloadType`）或返回 `RawFrame` 让上层自行处理（**逃生舱**）。

**P6 出口**：伪头全位组合解析往返；TX 字节 = encode 结果（注入 send 捕获字节断言）；RX 注入假字节 → RawFrame/NciMessage；connect 前 send 的显式错误；注入测成功 + 错误路径全绿。

### P7 — 集成测试（`tests/`）

**目标**：跨模块合流，happy path + 每个错误变体都在注入边界下跑通。

- `tests/control.rs`：注入传输下 `Nfc` 全命令 happy path + 每个错误变体；`events()` 多事件合并读取。
- `tests/nci.rs`：`NciSocket` 注入下 send/recv/recv_nci 全路径。
- `tests/event.rs`：全事件消息 → `NfcEvent` 映射。
- `tests/se_io.rs`：请求字节 + 假回复消息 → 响应 APDU。
- `tests/llc.rs`：GET/SET_PARAMS、SDREQ/SDRES。

**P7 出口**：`cargo test` 全绿（默认 + `--no-default-features`）。

### P8 — doctest + examples

**目标**：每个公开 API 有可运行 doctest；真实硬件用法有 `no_run` doctest + example。

- 每个公开 API 有可运行 doctest（合成数据/注入传输）。
- `examples/list_devices.rs`（`Nfc::devices`）、`examples/subscribe.rs`（事件订阅打印）、`examples/virtual_nci.rs`（virtual NCI 冒烟：open `/dev/virtual_nci` → `Nfc::devices()` 看到它 → dev_up → start_poll → 读/写 NCI 帧，`no_run`，编译校验）、`examples/nfcsim.rs`（nfcsim 冒烟：`modprobe nfcsim` 后枚举 nfc0/nfc1 → nfc1 `start_poll_target(NFC_DEP)` + nfc0 `start_poll(NFC_DEP)` → 打印 `TargetsFound`/`TmActivated` 事件，`no_run`，编译校验）。
- 真实硬件用法 `no_run` doctest。

**P8 出口**：`cargo test --doc` 全绿；`cargo build --examples` 编译通过。

### P9 — 质量门全绿（提交前全量）

**目标**：四道质量门全部通过，特性矩阵（默认 + 无默认）都绿。

- `cargo fmt --all -- --check`
- `cargo clippy --all-targets -- -D warnings`
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`
- `cargo test` 与 `cargo test --no-default-features`

**P9 出口**：以上全部绿；`#![warn(missing_docs)]` 常驻且无缺文档告警。

### P10 — 仓库卫生（对照 AGENTS.md §4.4/§5 逐项）

**目标**：发布级仓库卫生一次修完，不留尾巴。

- Cargo.toml：description（**去掉 "NETLINK_NFC" 错误表述**）/documentation/authors（contributors）/include（含 CHANGELOG、tests，不含 DESIGN.md）/[lib]/[features]（default=["std"]，`std=["dep:libc"]`）。
- README 重写（四个徽章 + 总览 + 一个主示例）；LICENSE 版权行 contributors；.gitignore 补 `/Cargo.lock`；新建 CHANGELOG.md（Keep a Changelog，[0.1.0] 列全部能力）与 `.github/workflows/ci.yml`（四 job，`RUSTFLAGS="-D warnings"`）。
- `.md` 无意义硬换行清理。

**P10 出口**：AGENTS.md §4.4/§5 清单逐项勾完（README 四徽章、include 不含 DESIGN.md、LICENSE contributors、Cargo.lock 不提交等）。

### P11 — 一次干净提交

**目标**：全部绿后一次性写入正式目录并单次提交。

- 一次性写入正式目录（从 `/tmp/linux-nfc-dev` 复制，确保不含 `/target`、`Cargo.lock`）→ `git add` → 单次 commit；后续修改 `--amend`。
- 提交前再次跑 P9 质量门；提交后 `git status` 干净。

**P11 出口**：单次 commit 完成；`git status` 干净。

### P12 — 验证与收尾（见第二部分）

**目标**：按第二部分三档验证执行并记录。

- 本机无 root 无硬件：P12 在本机的部分 = 确认第一档（fixture/注入）全绿 + examples 编译通过。
- 若本机/其他机器有 root 可加载 `CONFIG_NFC_SIM`/`CONFIG_NFC_VIRTUAL_NCI`：执行 §4 第二档（nfcsim 控制面 + virtual NCI 数据面）。
- 真机硬件：执行 §5 第三档（由有硬件的用户/后续会话完成）。

**P12 出口**：第一档全绿 + examples 编译；第二档（若可）逐项打勾；真机项标注"待验证"，不假装通过。

## 2. 阶段依赖图（不许并行跳步）

```
P0 fixture ──> P1 nl.rs ──> P3 error.rs ──> P4 device.rs ──> P5 ctrl.rs ──┐
P0 fixture ──> P2 nci.rs ─────────────────────────────> P6 rawsock.rs ────┤
                                                                          ▼
                    P7 集成 ──> P8 doctest ──> P9 质量门 ──> P10 卫生 ──> P11 提交 ──> P12 验证
```

- P0 必须先于一切（fixture 是地基）。
- P1 与 P2 可并行（两个独立纯函数模块），但都依赖 P0；P3（error）依赖 P1（消息层错误映射），P4（device）依赖 P3，P5（ctrl）依赖 P3/P4/P1；P6（rawsock）依赖 P2/P3。
- P5 与 P6 合流后 P7 集成测试；P7→P8→P9→P10→P11→P12 严格串行。
- 每阶段「出口」不满足**不许进下一阶段**；发现与 DESIGN.md 事实不符 → 先改 DESIGN.md 核实记录再动代码。

---
# 第二部分 · 验证计划（三档递进）

## 3. 第一档：本机合成 fixture + 注入（实现时就要全绿）

> 这一档在开发机 CI 上跑，覆盖**机制逻辑**（消息层字节、NCI 头位域、伪头、事件映射、错误映射、命令构造）。任何真实硬件都碰不到。**这是提交前必须全绿的底线。**

- 消息层：预期字节 fixture 逐字节断言；dump 多消息；NLMSG_ERROR。
- NCI：`decode(encode(x))==x` 全变体；边界长度；未知值降级。
- 伪头：全位组合解析；TX 无伪头断言。
- 注入：netlink/raw socket 成功 + 每个错误变体。
- 事件：全事件形状；`EAGAIN`→空。
- 通过标准：`cargo test`（默认 + 无默认）全绿；examples 编译通过（`cargo build --examples`）。

## 4. 第二档：真实内核验证（半真机 · 无真机硬件 · 需 root）：nfcsim（控制面）+ virtual NCI（数据面）

> **一键执行（2026-08-08 起有自动化）**：`sudo scripts/verify_kernel_no_hw.sh --path nfcsim|virtual-nci|all`——root 机器上自动 modprobe 模块、跑 Rust 验证程序（`examples/verify_kernel_no_hw.rs`，含 NCI 对答线程）、卸载模块、输出 PASS/FAIL 对照表。
>
> 这是本项目**独有的"无真机硬件也能做真实内核级验证"路径**，两条互补（见 DESIGN.md F6/F7）：① **nfcsim**（`CONFIG_NFC_SIM`，数字栈，`drivers/nfc/nfcsim.c`）——加载即注册一对虚拟设备 nfc0/nfc1，互发现覆盖**控制面全流程 + target 模式（TM/NFC-DEP）+ debugfs 错误注入**；② **virtual NCI**（`CONFIG_NFC_VIRTUAL_NCI`，`drivers/nfc/virtual_ncidev.c`）——open `/dev/virtual_nci` 注册一个**真实 NCI 控制器**（`/sys/class/nfc/` + netlink 可见），write 模拟控制器收帧、read 拿 NCI 核心要发的帧，NCI 核心处理后的通知投给 raw socket（内核自带的 NCI selftest `tools/testing/selftests/nci/` 就是用它）。**控制面两条都验证；NCI 数据面只能靠 virtual NCI**（nfcsim 是数字栈，不产生 `NFC_SOCKPROTO_RAW` 流量）。

**4.0 路径一：nfcsim —— 控制面真实内核验证（数字栈 · 最便宜 · 本机已装模块）**

> 本机 `CONFIG_NFC_SIM=m`（`nfcsim.ko` 已装，依赖 `nfc_digital.ko`），**有 root 即可 `modprobe nfcsim`**。加载即注册**一对**虚拟 NFC 设备 nfc0/nfc1（数字栈，只宣告 NFC-DEP），互发带 3–10 ms 随机延迟。它验证的是**真实内核 netlink 控制面全流程 + target 模式（TM/NFC-DEP）+ debugfs 错误注入**；但它是数字栈设备，**不产 NCI raw socket 流量**（`nfc_send_to_raw_sock` 仅 NCI 设备调用）——NCI 数据面仍靠 §4.2/§4.3 的 virtual NCI。

```sh
# 1. 加载（有 root；本机已装模块，无需编译）
modprobe nfc_digital && modprobe nfcsim
ls /sys/class/nfc/               # 应出现 nfc0、nfc1
cargo run --example list_devices # 应枚举到两个设备（NFC-DEP）
# 卸载：rmmod nfcsim
```

**互发现（控制面核心闭环）**
- 终端 A：`cargo run --example subscribe`（订阅事件）。
- 终端 B：`nfc1` 进 target 监听 → `start_poll_target(1, ProtocolSet::NFC_DEP)`；`nfc0` 进 initiator 轮询 → `start_poll(0, ProtocolSet::NFC_DEP)`。
- 数秒内（3–10 ms 延迟 × 数字栈握手）应收到：nfc0 的 `NfcEvent::TargetsFound`（NFC-DEP target）、nfc1 的 `NfcEvent::TmActivated`——**真实内核的多播事件链路（含 TM 模式）全验证**。
- `targets(0)` 应返回发现的 target（protocol=NFC_DEP）；`activate_target(0, idx, NFC_PROTO_NFC_DEP, CommMode::Passive)` 走 DEP link up；`llc_get_params(0)`/`llc_set_params(0)` 在 link up 后应可读可写（LLCP 参数；LTO 语义 `-EINPROGRESS` 也可触发验证）；`deactivate_target`/`stop_poll`/`dev_down` 逐项。
- `stop_poll`/`dev_down` 时观测 `TargetLost`/`TmDeactivated`。

**debugfs 错误注入（真实错误路径）**
- `/sys/kernel/debug/nfcsim/nfc0/dropframe`（u8，0664；目录名=设备名 `nfc%d`）：写 N>0 后接下来 N 帧被丢弃并递减 → 制造真实丢帧/超时，验证错误**类型化显式、不 panic**。
- 未挂 debugfs 时先 `mount -t debugfs none /sys/kernel/debug`。

**nfcsim 局限**
- 只宣告 NFC-DEP（其他协议不可测）；无 SE → `enable_se`/`disable_se`/`secure_elements`/`se_io` 不可测。
- 数字栈不产 NCI → `NFC_SOCKPROTO_RAW` 无流量 → `NciSocket` 数据面**不可在此验证**（见 §4.2/§4.3）。

**4.1 环境准备（virtual NCI）**
```sh
# 1. 确认内核支持（有 root 的机器）
zcat /proc/config.gz | grep -E "CONFIG_NFC=|CONFIG_NFC_NCI=|CONFIG_NFC_VIRTUAL_NCI="  # 或 grep /boot/config-$(uname -r)
# 若未编译：modprobe virtual_ncidev（模块方式）或重编内核（配置项如上）
# 2. 加载后应有设备节点
ls -l /dev/virtual_nci          # 默认 root 可读写（S_IRUSR|S_IWUSR）
id                             # 需要 root，或 chmod/udev 授权
```

**4.2 控制面（virtual NCI · 真实 netlink 路径）**
- 开一个 shell 持有 `/dev/virtual_nci`（open 即注册设备，close 即注销）；设备索引可用 ioctl `IOCTL_GET_NCIDEV_IDX`=0 取（内核 selftest 同款）：
  ```sh
  # 终端 A（保持打开；拿到设备索引 N，下面假设为 0）
  exec 3<>/dev/virtual_nci
  # 终端 B
  ls /sys/class/nfc/                # 应出现 nfc0
  cargo run --example list_devices  # 应枚举到 nfc0（name "Virtual NCI device" 之类）
  ```
- 订阅事件：`subscribe` example 先跑，再在终端 B `dev_up(0)`/`dev_down(0)`——应收到 `NfcEvent::DeviceAdded`（open 时）/`DeviceRemoved`（close 时）。
- `dev_up(0)` 触发 NCI 核心发 `CORE_RESET_CMD`；**按内核自带 selftest（`tools/testing/selftests/nci/nci_dev.c`）的 NCI 1.0 精确字节对答**（这些字节就是内核验证过的，直接照抄）：
  ```sh
  # 终端 A 读 CORE_RESET_CMD（应精确等于 {0x20,0x00,0x01,0x01}）
  dd if=/dev/virtual_nci bs=1 count=8 2>/dev/null | xxd
  # 终端 A 写回 CORE_RESET_RSP（{0x40,0x00,0x03,0x00,0x10,0x01}：status=0, NCI 1.0, cfg=1）
  printf '\x40\x00\x03\x00\x10\x01' >&3
  # 终端 A 读 CORE_INIT_CMD（{0x20,0x01,0x00}），写回 CORE_INIT_RSP（selftest 的 nci_init_rsp，28 字节）
  # 终端 A 读 RF_DISCOVER_MAP_CMD（{0x21,0x00,0x07,...}），写回 nci_rf_disc_map_rsp（{0x41,0x00,0x01,0x00}）
  # 至此 dev_up 握手完成，devices() 的 powered 应变 true
  # NCI 2.0 变体（selftest 的 *_v2 数组：CORE_RESET_RSP_V2={0x40,0x00,0x01,0x00} + CORE_RESET_NTF、CORE_INIT_CMD_V2={0x20,0x01,0x02,0x00,0x00}、CORE_INIT_RSP_V2）同理
  ```
- `start_poll(0, ProtocolSet::all())` 后 NCI 核心发 `RF_DISCOVER_CMD`（selftest 的 `nci_rf_discovery_cmd`）；写回 `nci_rf_disc_rsp`（`{0x41,0x03,0x01,0x00}`）后再写 `nci_rf_activate_ntf`（RF_INTF_ACTIVATED_NTF）→ **真实内核**应投递 `NfcEvent::TargetsFound`（多播）并给 raw socket 投对应 NCI 通知。
- `stop_poll`（NCI 核心发 `RF_DEACTIVATE_CMD`=`{0x21,0x06,0x01,0x00}`）/`dev_down` 对应 NCI 帧流同样可观测（selftest 的 `nci_rf_deact_rsp`/`nci_rf_deact_ntf`）。

**4.3 数据面（virtual NCI · 真实 raw socket 路径）**
- 构造一个 `NciSocket::open(0, target_idx, protocol)`（需先有激活的 target；virtual NCI 场景下 target 由你写的 `RF_INTF_ACTIVATED_NTF` 模拟）。
- 往 `/dev/virtual_nci` write 一个 NCI 通知帧 → 通过真实内核 `nfc_send_to_raw_sock` → `NciSocket::recv()` 应收到带伪头的 `RawFrame`，`recv_nci()` 解析出头字段——**伪头字节、payload_type=NCI 全链路真实验证**。
- 通过 raw socket `send()` 发 NCI 数据帧 → 应出现在 `/dev/virtual_nci` 的 read 中（NCI 核心要发给"控制器"）。

**4.4 已知限制（第二档不覆盖，见 §5）**
- **nfcsim（路径一）**：只宣告 NFC-DEP（其他协议不可测）；无 SE → `enable_se`/`disable_se`/`secure_elements`/`se_io` 不可测；**数字栈不产 NCI raw socket 流量** → `NciSocket` 数据面不可测。
- **virtual NCI（路径二）**：无 NFC_DEP（宣告协议不含它）→ LLC/LLCP、target 模式（TM）不可测；无 SE → SE 类命令不可测；单帧缓冲（未读走前新帧丢弃）→ 高频/突发场景不可测。
- 两者都无真实 RF → 真实卡数据、时序不可测（第三档）。
- 需要通过判据：§4.0/§4.1 的 nfcsim 流程与 §4.2/§4.3 的 virtual NCI 流程全部与库 API 预期一致，错误显式。

> **第二档验证结论（2026-08-08 · root docker 真内核）**：按上述判据，**第二档"范围内"验证通过**——nfcsim **14 passed / 0 failed / 1 skipped**（skip=`TM_ACTIVATED`：nfcsim 数字栈 initiator 单侧完成 DEP，配对 TG 不多播该事件，文档化驱动行为）；virtual NCI **10 passed / 0 failed / 1 info**（info=`virtual NCI dev index`，非失败）。验证过程抓出并修正了 6 个真实问题（stale 二进制、RX 格式、connect 激活、SOCK_SEQPACKET 类型、sockaddr padding、TARGETS_FOUND 事件判据）。
>
> **⚠️ "范围内通过" ≠ 全库通过**：SE 类命令（`enable_se`/`disable_se`/`secure_elements`/`se_io`）、LLC/LLCP 与 target 模式（TM）完整激活、真实 RF/卡数据/时序**不在第二档能力内**（见上"已知限制"）。这些 API 目前只有第一档注入测试背书，**第三档（真机）之前不得宣称"已验证"**（§6 行 10–14 保持"待验证"）。

**4.5 断点记录（2026-08-19 会话）——virtual NCI 握手失败，dev_up 卡在 CORE_RESET_RSP 之后**（接手本任务的会话必读）

> 本小节记录调试会话的中断现场，供新会话直接续接。**nfcsim 路径（§4.0）+ 行 6/7 已验证全绿；virtual NCI 路径行 8/9 未达。** 当前状态：
> - **报告**：summary 3 passed / 2 failed / 1 skipped / 2 info；`dev_up + NCI handshake` FAIL（`powered=Some(false)`）、`event TARGETS_FOUND` FAIL、`targets(dev)` INFO 0、data plane SKIP。
> - **responder transcript**（含新增 `[NCI read]`/`[NCI<-]`/`[NCI->]` 日志）只有两步：`[NCI read] 4 bytes: [20, 00, 01, 01]`（CORE_RESET_CMD，payload=[01]）→ `[NCI->] [40, 00, 03, 00, 10, 01]`（CORE_RESET_RSP，write 返回成功无报错）。**之后内核再也不发任何帧**（无 CORE_INIT_CMD），responder 继续阻塞在 read()。
> - **dmesg**（每轮 `pkexec dmesg -C` 后重跑再抓）：`nfc_register_device: dev_name=nfcx` → `nfc_dev_up: dev_name=nfc0` → `nfc_rfkill_*` → 约 5s 后 `__nci_request: wait_for_completion_interruptible_timeout failed 0`（NCI_RESET_TIMEOUT=5s 超时打印，内核源码 exact 措辞）→ 才出现 `nfc_start_poll: dev_name=nfc0`。**注意：本次失败是"dev_up 握手没完成"，与早期旧二进制（stale）跑出来的"握手成功、只 TARGETS 失败"是两码事**——继续排错以本小节为准。

**已核实的内核侧事实（源码逐行对照，行号内嵌）**
- 本机：`7.1.6-1-cachyos-bore-lto`；selftests 的 CORE_RESET_RSP={40,00,03,00,10,01} 与我们的完全一致；开 NCI 1.0 模式跑（CMD payload 01=RESET）。
- `nci_open_device`（nci_core.c:474-543）顺序：`ops->open` → `set_bit(NCI_INIT)` → `ops->init` → `__nci_request(nci_reset_req, NCI_RESET_REQ_TIMEOUT=5000)` →（成功才）`ops->setup` → `__nci_request(nci_init_req, NCI_INIT_TIMEOUT=5000)` → `ops->post_setup` → `nci_init_complete` → `clear_bit(NCI_INIT)` → `set_bit(NCI_UP)`。**reset/init 任何一个失败，NCI_UP 不会置位**。
- `nci_reset_req` 发 `CORE_RESET_CMD`（CMD=0x01）；复位响应处理 `nci_core_reset_rsp_packet`（nci_rsp.c:28-45）仅在 `skb->len != 1` 且 payload[0]==0 时 `nci_req_complete`。发我们的 RSP（3 字节 payload，first=0 状态码=0）符合。
- **响应帧的丢弃路径（重点嫌疑）**：
 1. `virtual_ncidev_write` → `nci_recv_frame`（nci_core.c:1351-1367）——**在 `write()` 时若 `!test_bit(NCI_UP) && !test_bit(NCI_INIT)` → `kfree_skb` 静默丢弃并返回 -ENXIO**，且**驱动把 `-ENXIO` 直接透传为 write() 返回值**（`virtual_ncidev.c` 的 write 实现没有吞错）；**如果 write() 返回 -ENXIO，responder 会打出 write error——我们观察到的"write 成功"说明写时 NCI_INIT 已置位（时序上内核先 setbit 再发 CORE_RESET_CMD，responder 是响应后才回写，所以这一步应当 OK**）。
 2. `nci_rx_work`（nci_core.c:1559-1607）：`nci_valid_size` 校验（len≥3 且 len≥3+plen；**注意 plen==0 且 MT≠0x20-0x3F 视为非法丢弃**）→ MT 分发。reset RSP 满足校验。
 3. `nci_rsp_packet` → `nci_core_reset_rsp_packet` → `nci_req_complete` → completion 唤醒 `__nci_request`。
- **另一个关键事实：`nci_recv_frame` 内部的丢弃是静默的，`virtual_ncidev_write` 只有一种返回**（返回 `count` 或负 errno），**没有中间状态** —— 所以"write 成功但帧没进 rx 队列"的唯一可能入口就是 `send_buff` 逻辑或 `nci_recv_frame` 的 flags 判空，见下列候选。

**候选原因（按嫌疑降序，下次会话逐一排除）**
1. **[已排除] 设备索引错位**：`examples/verify_kernel_no_hw.rs:454` 的 `virtual_dev_index` 已先用 ioctl `IOCTL_GET_NCIDEV_IDX` 拿索引（失败才回退 `devices()`），`dev_up(dev)` 用的是它——**索引不是硬编码 0**。仍可在脚本里 `ls /sys/class/nfc/` 佐证每次 run 只注册一个设备。
2. **stale 二进制污染**（高嫌疑）：脚本在 pkexec（EUID=0）下会跳过 `cargo build`，**跑的是 `target/release/` 里旧的二进制**（本次会话就踩过一次：以为成功的那轮其实是旧版）。**每次 run 前必须无 root 先 `cargo build --release --examples verify_kernel_no_hw` 成功、确认产物 mtime 更新，再 pkexec 跑脚本，并把构建输出纳入判断**；若嫌 IDE 步骤多，可临时把脚本 skip-build 分支去掉。另注意 responder 的 O_NONBLOCK read 与 `virtual_ncidev_read` 的 `wait_event_interruptible`（verify 例 96-100 行）语义：**内核若在 send_buff 未清空时再发一帧会被静默丢弃**（`virtual_ncidev.c:58` `if (vdev->send_buff || !vdev->running)`）——所以"只读到 reset cmd"也可能意味着 reset RSP 写回前/后 send_buff 竞争，同样靠 kprobe 区分。
3. **responder 对 RSP 的写与内核读的时序**：responder read 到 4 字节后立即 write；内核 rx 工作队列调度是否有时间窗导致帧被 `nci_valid_size`/flags 卡住——用下面的 kprobe 一次看清，不必猜。
4. **virtual_ncidev 的 O_NONBLOCK 语义差异**：`virtual_ncidev_read` 用 `wait_event_interruptible`（kernel 7.1.6 主线源码确认**不理会 O_NONBLOCK**），但"写回 RSP → 内核再发下一帧"依赖 responder 一直在 read；若 responder 线程死在某处，`[NCI read]` 日志会停（我们观察到此现象），**加一行"responder 线程退出/panic 时打印"**。
5. **内核版本差异**：本机 7.1.6-cachyos 与核对过的 mainline 源码的差异（如 send_buff 一次性读取、`nci_recv_frame` 的 flags 判等改过）——**优先用"内核侧打点"排除，而不是猜**。

**下一步（可执行清单，新会话按序做）**
1. 先修第 2 条（build 后再跑，确认不是 stale）+ 补 responder 线程退出打印（第 4 条）。
2. **给内核侧打点**（一次性，只读）：`sudo perf probe`/`trace` 或 `bpftrace` 在 `nci_recv_frame`、`nci_rx_work`（含 nci_valid_size 结果）、`nci_rsp_packet`、`nci_core_reset_rsp_packet`、`virtual_nci_send`、`virtual_ncidev_write` 上加 kprobe（若没 bpftrace，用 `perf trace --bpf --e 'probe:nci_*'`），重跑一次：**确认 RSP 到底死了哪一环节**（没进 `nci_rx_work`=驱动层问题；进了但没 complete=处理层问题）。这一步能彻底收敛"帧是否被内核消费"。
3. 对照内核源码重看 `nci_core.c` 的 `nci_recv_frame` flags 判据与 `virtual_ncidev.c` 的 read/write 实现，确认本机（`/lib/modules/$(uname -r)/build` 里若没有该文件就用已核到的 mainline 源码）。**若发现与源码不同（如 flags 判据时序），改 verify 的时序适配，不改库**。
4. 内核对 RSP 的完整闭环是 `dev_up` 后 `powered=true`（`devices()`），本需求闭环即 §6 行 8 的通过标准。
5. **参考源码位置（已核对，无需联网）**：`/tmp/opencode/nci_core.c`（`nci_open_device`/`nci_recv_frame`/`nci_rx_work`/`nci_valid_size`）、`/tmp/opencode/nci_rsp.c`（`nci_rsp_packet` 分发与 reset rsp 处理）、`/tmp/opencode/nci.h`（opcode/常量）、`/tmp/opencode/virtual_ncidev.c`（read/write/send_buff 单槽）。本机内核源码树 `/lib/modules/$(uname -r)/build/drivers/nfc/` 目录不完整（无 virtual_ncidev.c），以 `/tmp/opencode` 主线为准，如遇行为差异再单独取证。

> **续接结果（2026-08-08，root docker 真内核，virtual NCI 全绿）**：§4.5 的 dev_up 卡 CORE_RESET_RSP 已定位为 **stale 二进制污染**（旧版 `verify_kernel_no_hw` 的 `reply!` 宏把数组字面量推断成 `[i32; N]`，`write()` 发出 i32 原始字节 `{40,00,00,00,00,00}` → plen=0 被 `nci_valid_size` 静默丢弃，bpftrace `sk_skb_reason_drop` 证实 reason=2）。重构后全链路：
> - dev_up 握手（CORE_RESET/INIT/RF_DISCOVER_MAP/2×CORE_SET_CONFIG）、start_poll（RF_DISCOVER_CMD）、注入 RF_DISCOVER_NTF(LAST) → `TARGETS_FOUND` 事件 + `targets()` 1 个 target、`NciSocket::open+connect`（SELECT_CMD → **必须再注入 `RF_INTF_ACTIVATED_NTF` 内核才 `nci_req_complete`**，否则 5s 超时 -ETIMEDOUT）、数据面 `send`（纯 NCI 字节被包成 DATA 帧）→ responder 回 DATA 帧 → `recv()` 收到 `[0x00, 40,00,03,00,10,01]` 剥 1 字节 NFC 头后解码 CORE_RESET_RSP、dev_down 全通。
> - **关键内核事实修正**（已写入 DESIGN.md F2）：SOCK_SEQPACKET 数据面 RX 格式是 **1 字节 NFC 头（`NFC_HEADER_SIZE`=1，值 0x00）+ NCI 载荷**，不是 2 字节伪头；2 字节伪头只投给 SOCK_RAW 嗅探 socket（`nfc_rawsockets` 列表只在 `sock->type==SOCK_RAW` 时加入）。库 `NciSocket::recv`/`recv_nci` 已按此修正，单测/集成测试/doctest 同步更新。
> - 最终：**nfcsim 14 passed / 0 failed / 1 skipped；virtual NCI 10 passed / 0 failed / 1 info**（§6 行 6–9 已验证）。

## 5. 第三档：真机硬件验证（有硬件时逐项执行）

### 5.0 硬件/系统要求

**推荐硬件（按易得性排序）**：
- **PN533 系 USB 读卡器**（内核驱动 `pn533_usb`）：如 **ACR122U**、SCL3711、PN531/PN533 USB 套件——最通用、最便宜。
- **Sony PaSoRi RC-S380**（USB，内核驱动 `port100`）。
- **树莓派 + PN532 模块**（I2C/SPI/UART，内核 `pn532_i2c`/`pn532_spi` 等）——适合嵌入式。
- **NXP NCI 原生评估板**（PN7160/PN7462 等，驱动 `nxp-nci`）——最能测 NCI 原生路径。
- 至少一张卡/标签：MIFARE Classic、NTAG21x（ISO14443A）、ISO15693（如 ICODE SLIX）、FeliCa（RC-S380 用户）。
- 可选：另一台带 NFC 的手机（target 模式/卡模拟对测）。

**内核要求**：`CONFIG_NFC` + `CONFIG_NFC_NCI` + 对应驱动（`pn533_usb`/`port100`/`nxp-nci` 等）。优先近主线内核。

**前置检查**：
```sh
ls /sys/class/nfc/               # 应有 nfc0 等
ls -l /dev/nfc*                  # 若没有，udev 规则/手动 mknod（major 由驱动注册）
id                               # 权限
cargo run --example list_devices # 枚举
```

**一键执行（2026-08-08 起）**：`sudo scripts/verify_real_hw.sh [--dev N] [--card-timeout-ms 30000]`——自动逐项跑 `examples/verify_real_hw.rs`（§5.1 控制面 + §5.2 数据面 + §5.3 错误路径 + §5.5 闭环），按 §6 输出对照表；卡贴近/对测手机等交互项有提示与超时（超时标 SKIP 不失败）。

### 5.1 控制面验证（设备/target/SE/LLC/事件）

| 项 | 操作 | 通过标准 | 对应 API |
|---|---|---|---|
| 设备枚举 | 插拔读卡器，`list_devices` 前后对比 | 枚举正确、DEVICE_ADDED/REMOVED 事件收到 | `devices`/`events` |
| DEV_UP/DOWN | `dev_up(0)` 后 `devices()` 的 powered=true | 状态翻转、错误显式 | `dev_up`/`dev_down` |
| START_POLL(IM) | 卡贴近，`start_poll(0, all)`（initiator 用 NFC_ATTR_PROTOCOLS） | 收到 `TargetsFound` | `start_poll` |
| STOP_POLL | 卡拿开，`stop_poll(0)` | 停止、`TargetLost` 语义正确 | `stop_poll` |
| GET_TARGET | `targets(0)` | 字段与卡一致（SENS_RES/NFCID1/ATS 等按协议） | `targets` |
| ACTIVATE/DEACTIVATE | 对发现的 target `activate_target`→`deactivate_target` | 状态机正确 | `activate_target`/`deactivate_target` |
| 卡模拟（TM） | `start_poll_target(0, NFC_DEP)`，用另一台手机/读卡器发现本机 | `TmActivated` 事件、`TmDeactivated` 正确 | `start_poll_target` |
| LLC 参数 | `llc_get_params(0)`；`llc_set_params` | 往返一致；LTO 在 link up 后设 → `InProgress` | `llc_get_params`/`llc_set_params` |
| LLC_SDREQ | 对支持 LLCP 的 peer 发 SDP 查询 | 收到 `LlcSdres` 事件 | `llc_sdreq` |
| SE 枚举 | `secure_elements(0)` | 与设备实际 SE（UICC/Embedded）一致 | `secure_elements` |
| SE 使能/禁用 | `enable_se`/`disable_se` | 状态翻转、SE 事件收到 | `enable_se`/`disable_se` |
| SE_IO | 对支持 APDU 的 SE 发 SELECT AID + 命令 | 收到响应 APDU 且字节正确 | `se_io` |

### 5.2 数据面验证（NCI 消息流 + 真实卡数据 + 伪头）

- **NCI 握手**：`dev_up` 后读卡器固件真实 NCI 帧流（可用 `strace -e sendto,recvfrom` 观察 netlink + AF_NFC）；确认 `CORE_RESET_RSP`/`CORE_INIT_RSP` 解析正确。
- **RF 发现闭环**：`start_poll` → 真实 `RF_DISCOVER_NTF`（raw socket 收到）→ `TargetsFound` → `activate_target` → 真实 `RF_INTF_ACTIVATED_NTF` → raw socket 收发 NCI 数据帧（如 ISO-DEP APDU 往返）→ `deactivate_target` → `RF_DEACTIVATE_NTF`。
- **伪头真实字节**：`NciSocket::recv()` 打印 `RawFrame{device_index, direction=RX, payload_type=NCI}`；对照 `nfc_send_to_raw_sock` 的 2 字节布局（`data[0]`=设备索引、`data[1]=(direction&1)|(payload_type<<1)`）。
- **真实卡数据**：MIFARE/NTAG/FeliCa/ISO15693 各读一次 `targets()`，验证各协议字段（NFCID1/SENSB_RES/SENSF_RES/ISO15693_UID/ATS）类型化解析正确。
- **非 NCI 控制器**（如纯 digital 栈的 pn533 非 NCI 模式/port100、nfcsim）：**不产生 `NFC_SOCKPROTO_RAW` 流量**（`nfc_send_to_raw_sock` 仅 NCI 设备调用，已核实）——`NciSocket` 只对 NCI 控制器有数据；`payload_type` 位域（0–4）仍按 nfc.h 全值解析并降级（`UnknownPayloadType`/`RawFrame` 逃生舱），作为对未知/未来载荷类型的健壮性。

### 5.3 错误场景（真实触发条件）

| 场景 | 操作 | 期望 |
|---|---|---|
| 家族不存在 | 无 `CONFIG_NFC` 的内核上 `Nfc::new()` | `FamilyNotFound`/`Netlink` 显式错误 |
| 权限不足 | 非 root 无 udev 授权时访问 | `PermissionDenied` |
| 无此设备 | `dev_up(999)` | `NoSuchDevice`（内核 `-ENODEV`） |
| poll 冲突 | 已 `start_poll` 再 `start_poll` | 内核错误类型化透传（视控制器，`EBUSY`/`EINPROGRESS`） |
| 参数错误 | `llc_set_params` 传非法 LTO | `InProgress`（link up 后）/`EINVAL`（参数错） |
| SE 不可用 | 无 SE 的设备上 `enable_se`/`se_io` | 显式错误，不 panic |
| 载荷超长 | `NciMessage` payload >255 | `PayloadTooLong` |
| 非法 NCI 帧 | `recv_nci` 收到 <3 字节 | `InvalidHeader` |

### 5.4 硬件与架构维度（跨设备/内核/架构）

1. **控制器家族**：NCI 原生（nxp-nci/虚拟 NCI）vs 非 NCI digital 栈（pn533 非 NCI、port100、nfcsim）——**只有 NCI 控制器给 raw socket 投帧**（`nfc_send_to_raw_sock` 仅 `nci/core.c` 调用，payload_type=NCI=1，已核实）；digital 栈设备**不产生 `NFC_SOCKPROTO_RAW` 流量**。库的 `RawFrame`/`recv_nci` 仍按 `payload_type` 全值（0–4）健壮解析：NCI 走 `recv_nci`，未知类型走 `RawFrame` 逃生舱。
2. **内核版本差异**：`START_POLL` 的 IM/TM 属性（4.9+）；`virtual_ncidev`（5.12+）；genetlink 家族解析行为差异。**在 ≥2 种内核（主线 + 一个 LTS/发行版）上重跑 5.1/5.2/5.3，发现差异记入 CHANGELOG/文档的支持范围**。
3. **传输形态**：USB vs I2C/SPI/UART——对库 API 透明，但影响驱动选择与设备名；`devices()` 的 `name` 字段应如实反映。
4. **SE 形态**：嵌入式 SE vs UICC（SWP）——`secure_elements()` 的 `SE_TYPE` 字段区分。
5. **字节序**：netlink 属性与 sockaddr_nfc 的 u32 是 **native 序**；NCI 帧是字节流（多字节字段按 NCI 规范 MSB first）——`sockaddr_nfc` 构造用 native 序（与 C `struct` 一致），NCI 载荷字节序由上层解释（机制层透传）。
6. **权限/udev**：`/dev/nfc*` 节点由 udev 创建；非 root 需 udev 规则/组授权。

### 5.5 端到端闭环（完整真实链路）

```
Nfc::new() 订阅事件
  → devices() 找到 nfc0
  → dev_up(0)（NCI 核心握手完成）
  → start_poll(0, 所有协议)
  → 卡贴近 → 事件 TargetFound(NfcTarget)
  → NciSocket::open(0, target.index, protocol) + connect()
  → activate_target(0, target.index, protocol, PASSIVE)
  → NciSocket 收发 NCI 数据帧（如 ISO-DEP APDU 往返，字节与卡/读卡器预期一致）
  → deactivate_target(0, target.index)
  → stop_poll(0) → dev_down(0)
全程无错误、无 panic、字段与真实硬件一致
```

## 6. 验证对照表（逐行打勾）

| # | 项 | 对应 API/模块 | 现状原因 | 方法 | 通过标准 | 失败表现 |
|---|---|---|---|---|---|---|
| 1 | 消息层字节（第一档） | `nl.rs` | 无内核交互 | fixture 逐字节 | 构造→解析往返 | 字节不符 | **✅ 完成（2026-08-08）** |
| 2 | NCI 编解码（第一档） | `nci.rs` | 无内核交互 | 合成帧全变体 | `decode(encode(x))==x` | 位域错 | **✅ 完成（2026-08-08）** |
| 3 | 伪头解析（第一档） | `rawsock.rs` | 无内核交互 | 全位组合 | 方向/载荷类型正确 | 位错 | **✅ 完成（2026-08-08）** |
| 4 | 命令构造+注入（第一档） | `ctrl.rs` | 无内核交互 | 注入成功/错误 | 请求字节+错误映射 | 属性错 | **✅ 完成（2026-08-08）** |
| 5 | 事件映射（第一档） | `device.rs` | 无内核交互 | 合成消息 | 全事件+Unknown 降级 | 漏事件 | **✅ 完成（2026-08-08）** |
| 6 | nfcsim 控制面（第二档） | `Nfc` 设备/poll/事件 | 需 root（本机已装模块） | `scripts/verify_kernel_no_hw.sh --path nfcsim` | 枚举/up/down/start_poll/事件全通 | 显式错误 | **✅ 已验证（2026-08-08，root docker 真内核：14 passed / 0 failed / 1 skipped）** |
| 7 | nfcsim TM/DEP/LLC + 错误注入（第二档） | `start_poll_target`/`activate_target`/`llc_*` | 需 root | `scripts/verify_kernel_no_hw.sh --path nfcsim` | DEP target、dropframe 错误路径（TM_ACTIVATED 不可达，见注） | 事件缺失/误报 | **已验证**（2026-08-08：TARGETS_FOUND 事件可能晚于下一次请求到达，以 `targets()` 备证；TM_ACTIVATED 对 nfcsim 不当——数字栈 initiator 单侧完成 DEP，配对 TG 不多播该事件） |
| 8 | virtual NCI 控制面（第二档） | `Nfc` 全命令 | 需 root+5.12+ | `scripts/verify_kernel_no_hw.sh --path virtual-nci` | 枚举/up/down/poll/事件全通 | 显式错误 | **✅ 已验证（2026-08-08，root docker 真内核）**：dev_up 握手、start_poll(RF_DISCOVER_CMD)、注入 RF_DISCOVER_NTF→TARGETS_FOUND 事件、targets(dev)、connect(RF_DISCOVER_SELECT_CMD + 注入 RF_INTF_ACTIVATED_NTF 完成激活) 全通 |
| 9 | virtual NCI 数据面（第二档） | `NciSocket` | 需 root+5.12+ | `scripts/verify_kernel_no_hw.sh --path virtual-nci` | 数据交换请求/应答真实收到、NCI 解码正确 | 收不到/错位 | **✅ 已验证（2026-08-08，root docker 真内核）**：`sock.send` 的纯 NCI 字节被内核包成 DATA 帧发给控制器；控制器回 DATA 帧后内核把应答投给 socket（前置 1 字节 NFC 头 `0x00`），`recv()` 剥头后 `data=[40,00,03,00,10,01]` 并正确解码 CORE_RESET_RSP |
| 10 | 真机控制面（第三档） | `Nfc` | 需真机硬件 | `scripts/verify_real_hw.sh` | 全命令与硬件一致 | 显式错误 | **待验证（无 root/硬件）** |
| 11 | 真机数据面（第三档） | `NciSocket`/`nci` | 需真机硬件 | `scripts/verify_real_hw.sh` | 闭环+真实卡数据 | 字段不符 | **待验证（无 root/硬件）** |
| 12 | 真机错误（第三档） | `error.rs` | 需真实条件 | `scripts/verify_real_hw.sh` | 类型化透传 | 误报/panic | **待验证（无 root/硬件）** |
| 13 | 跨内核/控制器（第三档） | 全部 | 需多环境 | §5.4 | 行为一致 | 版本差异 | **待验证（无 root/硬件）** |
| 14 | 端到端闭环（第三档） | 全部 | 需完整链路 | `scripts/verify_real_hw.sh` | 全程无错 | 各步显式报错 | **待验证（无 root/硬件）** |

> **§6 打勾口径（2026-08-08）**：行 6–9 的 ✅ 表示**第二档范围内的验证通过**（§4.4 结论），不代表全库 API 都已真内核验证。行 10–14（第三档真机）仍为"待验证"，其中 SE/LLC/TM/真实 RF 在第二档不可测，必须等真机；不要把行 6–9 的 ✅ 误读为"全库完成"。

## 7. 验证后的收尾动作

- 验证中发现与预期不符 → 按「系统化调试」定位；先确认是**内核/驱动差异**还是**库实现 bug**。
- 确认的库 bug → 修 `src/` 对应模块 + 补 fixture/单测（本机可复现后再提交）。
- 确认的内核版本差异 → 在文档/CHANGELOG 记录支持范围。
- 全部通过后：在本文件第 6 节全部打勾，把结果写回 DESIGN.md（"已真机验证"标注），本文件保留为回归清单。
- 第二档/第三档未做（无环境）时：在 §6 表对应行标注"待验证"，不要假装通过。
