# linux-nfc — Linux 内核 NFC 子系统的完整机制层（netlink 控制面 + NCI raw socket 数据面）

> **项目当前状态（2026-08-08）**：实现完成并已提交（`2e8759c`），质量门全绿（fmt/clippy/doc/test 双特性矩阵；doctest 覆盖率 100%：95 个公开函数全有 doctest，67 个可运行、28 个真实内核 API 用 `no_run`，129/120 个 doctest 双特性矩阵全过）。内核事实 F1–F7 与清单 A 的 5 项已全部核实（见「清单 A 核实记录」），F2 在第二档真实内核验证后增补了数据面 socket type（SOCK_SEQPACKET）、`sockaddr_nfc` padding、RX 1 字节 NFC 头、`RF_INTF_ACTIVATED_NTF` 完成激活等修正（2026-08-08）。**第二档（root docker 真内核）验证：nfcsim 14 passed / 0 failed / 1 skipped、virtual NCI 10 passed / 0 failed / 1 info，判据范围内通过**（详见 `PLAN.md` §4.4 结论与 §6）；**⚠️ 范围内通过 ≠ 全库通过**——SE 命令、LLC/LLCP、target 模式（TM）完整激活、真实 RF/卡数据/时序不在第二档能力内，需第三档（真机硬件）验证（§6 行 10–14 保持"待验证"）。

## 背景：为什么存在这份文档（分层模型与术语）

> 本段是**自包含的上下文**，供首次阅读者（包括新会话中的 AI agent / 新协作者）理解本项目在整个 Rust 生态中的位置。后文的 "Layer 2 / 机制层 / 政策层 / 止步点" 等术语全部由本节定义，不需要任何外部对话背景。

### 问题背景：一类反复出现的生态缺口

Rust 生态中存在一类反复出现的缺口：很多领域已经有"能调用系统接口"的 crate，但缺少一个把该领域**协议 / 解析 / 正确性**做完整做正确的 crate——使用者被迫在自己的应用里反复实现同一份困难逻辑，而且很容易做错（嵌套属性、状态机、消息头、多播事件）。本 crate 就是为了填补这类缺口而设计。

### 四层模型

- **Layer 0 — 裸绑定**：`libc`、`libxcb` 等，直接暴露 syscall / C 接口。零安全、无错误语义。
- **Layer 1 — 薄安全封装**：`nix` 风格。把 syscall 包成安全函数（`Result`、RAII），但**没有解决领域问题**。
- **Layer 2 — 完整机制层（本 crate 的目标）**：把该领域的协议、解析、状态管理、类型化访问、错误语义做完整做正确。这是**正确性问题**。
- **Layer 3 — 政策 / 运行时 / 框架层**：事件循环、线程与异步模型、缓存策略、对象建模、业务决策。这是**偏好问题**。

### 核心原则（本 crate 的设计红线）

- **机制层必须做完整**：正确性问题不能甩给用户。
- **政策层必须留白**：不替用户决定偏好问题。"止步点"就是这两层的分界——再往前做一步，就是替用户做有分歧的决定，即"无端揣测约束用户行为"。
- **保留逃生舱**：提供 `as_fd()` / 原始访问等途径，让用户能接入自己的事件循环、缓存、策略。

### 参照系：fanotify-fid 之于 fanotify（本模式的原型）

`fanotify-fid`（Layer 2）把 fanotify 的协议层做完整：变长事件遍历、FID 记录解析、句柄回路径、可插拔缓存、RAII、带 man-page 级语义的错误类型。它刻意停在 Layer 2：不内置事件循环、不做 mount 自动发现、不强制缓存策略。本 crate 与 NFC 的关系同构：内核给的是"generic netlink 控制面 + AF_NFC raw socket 数据面 + NCI 消息"，正确编解码就是 Layer 2 的价值。

### 缺口分类（本 crate 的由来）

本 crate 属于 **A 类（完全空白）**：crates.io 上的 `nfc`/`nfc1`/`nfc1-sys` 全是 **libnfc（PC/SC 读卡器）** 的绑定，与内核 `CONFIG_NFC` 子系统是两套完全不同的东西。内核 NFC 子系统的机制层完全不存在。

### 术语速查

- **机制层** = Layer 2 = 本 crate 的"范围 / 必须做"。
- **政策层** = Layer 3 = 本 crate 的"非目标 / 必须不做"。
- **止步点** = 机制层与政策层的分界。
- **Layer 1** = 现有的薄封装（可能不存在，也可能存在但不顶用）。

## 定位

**一句话**：给 Linux 内核 NFC 子系统（`CONFIG_NFC`）提供完整、类型化的机制层——**netlink 控制面**（设备发现、up/down、轮询 target、secure element、事件多播订阅）+ **AF_NFC raw socket 数据面**（NCI 消息收发与编解码），而不是让每个使用者裸手搓 netlink 属性与 NCI 字节。

**关键澄清**：本 crate 面向的是内核 `CONFIG_NFC` 子系统（NCI 控制器），**不是** libnfc 的 USB/串口读卡器。名字里 `linux-` 前缀就是为了划清这个界限。

**重要修正**：主线 Linux **没有 `NFC_CMD_NCI_*` netlink 命令**（旧草案假设错误，已核实主线 `include/uapi/linux/nfc.h` 只有设备/target/SE 管理命令）。NCI 协议数据走 **AF_NFC raw socket**（`NFC_SOCKPROTO_RAW`），见 F2/F3。

**现状：为何缺少 Layer 2（机制层）**：

| 层 | 现状 | 问题 |
|---|---|---|
| Layer 1 | 裸 `NETLINK_GENERIC` socket + 裸 `AF_NFC` raw socket + 手写 NCI 字节 | 属性嵌套、多播订阅、NCI 消息头、raw socket 伪头部全要自己处理 |
| Layer 2 | **完全不存在** | crates.io 的 `nfc`/`nfc1` 是 libnfc（PC/SC）绑定，与内核 NFC 子系统无关；没有任何原生 Rust 机制层 |
| Layer 3 | 各应用 | 上层业务（卡模拟、NDEF、LLCP 之上） |

## 范围（机制层 · 必须做）

1. **generic netlink 控制面**：`NETLINK_GENERIC` socket 的 RAII 封装、家族解析（"nfc" v1）、**多播组 "events" 订阅**、命令/事件收发。
2. **设备管理**：`NFC_CMD_GET_DEVICE`（dump 枚举）、`DEV_UP`/`DEV_DOWN`、`DEVICE_POWERED` 状态。
3. **target 管理**：`NFC_CMD_START_POLL`/`STOP_POLL`（initiator 与 target 模式协议掩码）、`GET_TARGET`（dump）、`ACTIVATE_TARGET`/`DEACTIVATE_TARGET`；target 属性（SENS_RES/SEL_RES/NFCID1/SENSB_RES/SENSF_RES/ATS/ISO15693 UID 等）类型化。
4. **secure element**：`ENABLE_SE`/`DISABLE_SE`/`GET_SE`（dump）、`SE_IO`（APDU 往返）、SE 相关事件（ADDED/REMOVED/CONNECTIVITY/TRANSACTION）。
5. **LLC（LLCP）**：`LLC_GET_PARAMS`/`LLC_SET_PARAMS`（LTO/RW/MIUX）、`LLC_SDREQ`/`LLC_SDRES`（SDP URI 查询，嵌套属性）。
6. **事件**：多播订阅后接收 `NFC_EVENT_*`（DEVICE_ADDED/REMOVED、TARGETS_FOUND、TARGET_LOST、TM_ACTIVATED/DEACTIVATED、SE_*、LLC_SDRES、VENDOR），未知事件降级 `Unknown` 保留原文。
7. **AF_NFC raw socket 数据面**：`NFC_SOCKPROTO_RAW` socket 的 RAII、bind/connect、NCI 字节收发、**RX 2 字节伪头解析**。
8. **NCI 消息编解码**：3 字节头位域（MT/PBF/GID/OID/PLEN 与 ConnID）编码/解码 + 常见核心/RF/NFCEE 命令与通知的类型化构造器/解析器（纯函数，不编排流程）。

## 非目标（政策层 · 必须不做）

- APDU/NDEF/LLCP/SNEP 业务语义、卡模拟业务、libnfc 兼容、**NCI RF 流程编排**（何时 discover/select 是应用策略）、vendor 命令语义、线程/异步、事件循环。
- NCI 各命令**载荷内部的协议字段解析**（如 CORE_INIT_RSP 的 feature 位图、RF_DISCOVER_NTF 的 RF 参数）只做**保真透传**（`payload: Vec<u8>`），不逐字段解释——那是上层业务，机制层只保证"头正确、载荷不丢、可回溯"。

## 止步点：最大化替上层做事，同时不约束上层

- **做**：netlink 控制面（设备/target/SE/LLC/事件）+ NCI 消息编解码 + raw socket 数据面 + RX 伪头。
- **不做**：APDU/NDEF/LLCP/SNEP、卡模拟业务、libnfc 兼容、**NCI RF 流程编排**（何时 discover、何时 select 是应用策略）、vendor 命令语义、线程/异步。
- **逃生舱**：原始 netlink 消息收发接口、`NciSocket` 原始字节收发、`AsFd`。

**正面参照（linux-pstore 已实现）**：

- 数据永远给原始字节（`Record.data`），压缩记录同时给 `is_compressed()` 与 `decompressed()`，上层可以选择不解压。
- 解析失败的文件**仍被枚举和读取**（Unknown 类型），绝不丢数据。
- `clear()` 是唯一清除入口，完全显式，无任何"读完即清"的隐式行为。
- 系统相关探测抽成可注入函数（`open_inner`），既让系统分支（NotMounted）可单测，也让 API 保持单一职责。→ 本项目扩展到 netlink 与 socket 传输注入。

## 命名

`linux-nfc`：`nfc` 裸名已被 libnfc 系占用（`nfc`、`nfc1` 都是）；`linux-` 前缀明确指内核 NFC 子系统，避免与读卡器库混淆。

## API 草案

> 草案中的方法名/签名已随清单 A 核实结果定稿，实现时按此展开；每个公开 API 都要有 doctest（合成数据/注入传输），真实硬件用法给 `no_run` doctest + 可选 example。

```rust
// —— netlink 控制面 ——
pub struct Nfc { /* RAII: NETLINK_GENERIC socket + 家族 id + 多播订阅 + seq 计数器 + 乱序消息缓冲 */ }
impl Nfc {
    // 注：方法实际签名为 `&mut self`（seq 计数器与消息缓冲需要可变状态；与草图 `&self` 不同）。
    pub fn new() -> Result<Self>;                // 建 socket + GETFAMILY("nfc") + 订阅 events
    pub fn new_with_sock(sock: NetlinkSocket) -> Result<Self>; // 可注入（测试）
    pub fn devices(&self) -> Result<Vec<NfcDevice>>;           // GET_DEVICE + DUMP
    pub fn dev_up(&self, dev: u32) -> Result<()>;              // DEV_UP
    pub fn dev_down(&self, dev: u32) -> Result<()>;            // DEV_DOWN
    // START_POLL：initiator/target 模式协议掩码（见「清单 A 核实记录」第 1 项）
    pub fn start_poll(&self, dev: u32, protocols: ProtocolSet) -> Result<()>;        // initiator 轮询（NFC_ATTR_PROTOCOLS，全内核兼容）
    pub fn start_poll_target(&self, dev: u32, protocols: ProtocolSet) -> Result<()>; // target/卡模拟监听（NFC_ATTR_TM_PROTOCOLS，4.9+）
    pub fn start_poll_both(&self, dev: u32, im: ProtocolSet, tm: ProtocolSet) -> Result<()>; // 同时（至少一个非空）
    pub fn stop_poll(&self, dev: u32) -> Result<()>;
    pub fn targets(&self, dev: u32) -> Result<Vec<NfcTarget>>; // GET_TARGET + DUMP
    pub fn activate_target(&self, dev: u32, target: u32, protocol: u32, comm: CommMode) -> Result<()>;
    pub fn deactivate_target(&self, dev: u32, target: u32) -> Result<()>;
    pub fn llc_get_params(&self, dev: u32) -> Result<LlcParams>;   // LTO/RW/MIUX
    pub fn llc_set_params(&self, dev: u32, p: &LlcParams) -> Result<()>;
    pub fn llc_sdreq(&self, dev: u32, uri: &str, sap: u8) -> Result<()>; // LLC_SDREQ（SDP 查询）
    pub fn enable_se(&self, dev: u32, idx: u32) -> Result<()>;
    pub fn disable_se(&self, dev: u32, idx: u32) -> Result<()>;
    pub fn secure_elements(&self, dev: u32) -> Result<Vec<SecureElement>>; // GET_SE + DUMP
    pub fn se_io(&self, dev: u32, idx: u32, apdu: &[u8]) -> Result<Vec<u8>>; // SE_IO（APDU 往返，同步等回复）
    pub fn events(&self) -> Result<Vec<NfcEvent>>;             // 非阻塞读多播事件
    pub fn as_fd(&self) -> Option<BorrowedFd<'_>>;              // 逃生舱（注入传输无 fd 时为 None）
    pub fn send_raw(&self, msg: &[u8]) -> Result<()>;          // 逃生舱
    pub fn recv_raw(&self) -> Result<Vec<u8>>;                 // 逃生舱
}

pub struct NfcDevice { pub index: u32, pub name: String, pub protocols: ProtocolSet, pub powered: bool }
pub struct ProtocolSet { /* 位掩码，NFC_PROTO_*_MASK；empty/contains/iter/from_bits_truncate */ }
pub struct NfcTarget { pub index: u32, pub protocols: ProtocolSet, /* 内核送 supported_protocols 掩码（NFC_ATTR_PROTOCOLS），非单协议号 */ pub sel_res: Option<u8>, pub nfcid1: Option<Vec<u8>>, pub sensb_res: Option<Vec<u8>>, pub sensf_res: Option<Vec<u8>>, pub ats: Option<Vec<u8>>, pub iso15693_uid: Option<Vec<u8>>, /* ... 其余保持 raw */ }
pub enum NfcEvent {
    DeviceAdded(NfcDevice), DeviceRemoved(u32),
    TargetsFound(u32, Vec<NfcTarget>), TargetLost(u32, u32),
    TmActivated(u32, ProtocolSet), TmDeactivated(u32),
    SeAdded(..), SeRemoved(..), SeConnectivity(..), SeTransaction(..),
    LlcSdres(..), Vendor(..), Unknown(..),
}
pub struct LlcParams { pub lto: u8, pub rw: u8, pub miux: u16 }

// —— AF_NFC raw socket 数据面（NCI） ——
pub struct NciSocket { /* RAII: AF_NFC SOCK_RAW NFC_SOCKPROTO_RAW fd */ }
impl NciSocket {
    pub fn open(dev: u32, target: u32, protocol: u32) -> Result<Self>; // socket + bind sockaddr_nfc
    pub fn connect(&self) -> Result<()>;                    // connect → SS_CONNECTED（send 前提）
    pub fn send(&mut self, nci: &NciMessage) -> Result<()>; // 纯 NCI 字节（TX 无伪头）
    pub fn recv(&mut self) -> Result<RawFrame>;             // RX：2 字节伪头 + NCI 帧
    pub fn recv_nci(&mut self) -> Result<NciMessage>;       // 伪头 payload_type==NCI 时再解析
    pub fn as_fd(&self) -> BorrowedFd<'_>;                  // 逃生舱
}
pub struct RawFrame { pub device_index: u8, pub direction: RxTx, pub payload_type: PayloadType, pub data: Vec<u8> }

// —— NCI 消息编解码 ——
pub enum NciMsgType { Data, Command, Response, Notification }  // MT
pub struct NciMessage { pub msg_type: NciMsgType, pub pbf: Pbf, pub gid: u8, pub oid: u8, pub payload: Vec<u8> }
impl NciMessage { pub fn encode(&self) -> Vec<u8>; pub fn decode(bytes: &[u8]) -> Result<Self>; }  // 3 字节头
pub struct NciStatus(u8);  // OK=0x00 / REJECTED / ... / DISCOVERY_ALREADY_STARTED=0xa0 / ...
// 类型化命令/通知构造器（纯函数，不替上层编排流程）
pub fn core_reset(reset_type: u8) -> NciMessage;      // 载荷=[reset_type]（0=keep config, 1=clear config）
pub fn core_init() -> NciMessage;
pub fn rf_discover(configs: &[(u8, u8)]) -> NciMessage; // 载荷=[num_configs,(tech_and_mode,bit_rate)…]（忠实 NCI 载荷形状）
pub fn rf_discover_select(rf_disc_id: u8, protocol: u8, rf_interface: u8) -> NciMessage;
pub fn rf_deactivate(deact_type: u8) -> NciMessage;
// ... 见 F4

// 模块划分
//   src/nl.rs        generic netlink 消息层（纯函数，与 linux-ipvs 同款）
//   src/ctrl.rs      NFC 控制面（家族解析 + 多播订阅 + 命令/事件）
//   src/device.rs    设备/target/SE/LLC 类型
//   src/rawsock.rs   AF_NFC raw socket 数据面
//   src/nci.rs       NCI 消息编解码（纯函数）
//   src/error.rs     类型化错误
```

## 内核事实（已核实 · 2026-08-04，实现前无需重查）

> 全部逐条对照本机 `/usr/include/linux/nfc.h`、`genetlink.h`、`netlink.h` 与主线内核 `net/nfc/rawsock.c`、`include/net/nfc/nci.h` 逐字核实。

### F1. netlink 控制面（本地 nfc.h 逐字核实）

| 事实 | 出处 |
|---|---|
| Generic Netlink（`NETLINK_GENERIC`=16），家族名 `"nfc"`、版本 `1`（`NFC_GENL_NAME`/`NFC_GENL_VERSION`）；多播组名 `"events"`（`NFC_GENL_MCAST_EVENT_NAME`） | `nfc.h` |
| **主线没有 `NFC_CMD_NCI_*`**——NCI 不走 netlink；命令只有设备/target/SE/LLC/vendor | `nfc.h` + 主线 v6.1 核对 |
| 命令（枚举值 0–30，`enum nfc_commands` 顺序）：`UNSPEC`=0、`GET_DEVICE`=1、`DEV_UP`=2、`DEV_DOWN`=3、`DEP_LINK_UP`=4、`DEP_LINK_DOWN`=5、`START_POLL`=6、`STOP_POLL`=7、`GET_TARGET`=8、`EVENT_TARGETS_FOUND`=9、`EVENT_DEVICE_ADDED`=10、`EVENT_DEVICE_REMOVED`=11、`EVENT_TARGET_LOST`=12、`EVENT_TM_ACTIVATED`=13、`EVENT_TM_DEACTIVATED`=14、`LLC_GET_PARAMS`=15、`LLC_SET_PARAMS`=16、`ENABLE_SE`=17、`DISABLE_SE`=18、`LLC_SDREQ`=19、`EVENT_LLC_SDRES`=20、`FW_DOWNLOAD`=21、`EVENT_SE_ADDED`=22、`EVENT_SE_REMOVED`=23、`EVENT_SE_CONNECTIVITY`=24、`EVENT_SE_TRANSACTION`=25、`GET_SE`=26、`SE_IO`=27、`ACTIVATE_TARGET`=28、`VENDOR`=29、`DEACTIVATE_TARGET`=30 | `nfc.h`（`enum nfc_commands`） |
| 属性（枚举值 0–32，`enum nfc_attrs` 顺序）：`UNSPEC`=0、`DEVICE_INDEX`=1、`DEVICE_NAME`=2、`PROTOCOLS`=3、`TARGET_INDEX`=4、`TARGET_SENS_RES`=5、`TARGET_SEL_RES`=6、`TARGET_NFCID1`=7、`TARGET_SENSB_RES`=8、`TARGET_SENSF_RES`=9、`COMM_MODE`=10、`RF_MODE`=11、`DEVICE_POWERED`=12、`IM_PROTOCOLS`=13、`TM_PROTOCOLS`=14、`LLC_PARAM_LTO`=15、`LLC_PARAM_RW`=16、`LLC_PARAM_MIUX`=17、`SE`=18、`LLC_SDP`=19、`FIRMWARE_NAME`=20、`SE_INDEX`=21、`SE_TYPE`=22、`SE_AID`=23、`FIRMWARE_DOWNLOAD_STATUS`=24、`SE_APDU`=25、`TARGET_ISO15693_DSFID`=26、`TARGET_ISO15693_UID`=27、`SE_PARAMS`=28、`VENDOR_ID`=29、`VENDOR_SUBCMD`=30、`VENDOR_DATA`=31、`TARGET_ATS`=32 | `nfc.h`（`enum nfc_attrs`） |
| SDP 嵌套属性（`enum nfc_sdp_attr`）：`UNSPEC`=0、`URI`=1、`SAP`=2 | `nfc.h` |
| 协议：`NFC_PROTO_JEWEL`=1、`MIFARE`=2、`FELICA`=3、`ISO14443`=4、`NFC_DEP`=5、`ISO14443_B`=6、`ISO15693`=7；掩码 `1<<N`（`NFC_PROTO_*_MASK`） | `nfc.h` |
| RF 模式：`NFC_RF_INITIATOR`=0、`NFC_RF_TARGET`=1、`NFC_RF_NONE`=2；COMM：`NFC_COMM_ACTIVE`=0、`PASSIVE`=1 | `nfc.h` |
| SE：`NFC_SE_UICC`=0x1、`NFC_SE_EMBEDDED`=0x2；`NFC_SE_DISABLED`=0、`ENABLED`=1 | `nfc.h` |
| `sockaddr_nfc { __kernel_sa_family_t sa_family; __u32 dev_idx, target_idx, nfc_protocol; }`（native 序） | `nfc.h` |
| **genl 控制器把 `CTRL_ATTR_FAMILY_NAME` 类型为 `NLA_NUL_STRING`**（`.len = GENL_NAMSIZ - 1`）——GETFAMILY 的家族名属性必须以 NUL 结尾，否则 nla 校验失败、内核回 `-EINVAL`（第二档真实内核验证抓到并已修正 2026-08-08） | 主线 `net/netlink/genetlink.c`（`ctrl_policy_family`/`ctrl_policy_policy`） |
| **GETFAMILY 回复的 `CTRL_ATTR_MCAST_GROUPS` 是"每组一个按序编号容器"的二级嵌套**：外层 type=7 内含 type=1,2,… 的容器属性，容器内才是 `GRP_ID`(u32) + `GRP_NAME`(string)；且控制器用 `nla_nest_start_noflag`，**线上不带 `NLA_F_NESTED` 标志**（第二档抓取真实回复字节核实 2026-08-08；组 id 由内核动态分配，本机 "events"=29） | 真实内核回复字节 + 主线 `genetlink.c`（`ctrl_fill_mcast_group`） |
| **组订阅必须 `setsockopt(NETLINK_ADD_MEMBERSHIP, group_id)`**：`bind(nl_groups)` 在 socket 已被 GETFAMILY 交换 auto-bind 后会因 `nl_pid=0 != nlk->portid` 回 `-EINVAL`（第二档抓到并已修正 2026-08-08） | 真实内核 strace + 主线 `af_netlink.c`（`netlink_bind`） |

### F2. AF_NFC raw socket 数据面（主线 rawsock.c 逐字核实）

| 事实 | 出处 |
|---|---|
| **数据面 socket type 必须是 `SOCK_SEQPACKET`（`socket(AF_NFC, SOCK_SEQPACKET, NFC_SOCKPROTO_RAW)`，`NFC_SOCKPROTO_RAW`=0）**：`SOCK_RAW` type 分到 `rawsock_raw_ops`（`sock_no_connect`，嗅探模式，无法 connect/激活 target）；`SOCK_SEQPACKET` 才分到 `rawsock_ops`（`rawsock_connect`→`nfc_activate_target`）。`SOCK_RAW|SOCK_SEQPACKET`=7 是非法组合，`socket()` 直接回 `ESOCKTNOSUPPORT`（第二档抓到的 4 个 bug 之一） | `nfc.h` + `rawsock.c`（本机 nfc.ko 反汇编 `rawsock_raw_ops` 0x2888 / `rawsock_ops` 0x2978 + 真实内核验证 2026-08-08） |
| **`connect(sockaddr_nfc{dev_idx, target_idx, nfc_protocol})`** → `rawsock_connect` → `nfc_activate_target`；**send 前必须 `connect()`**（`rawsock_sendmsg` 要求 `SS_CONNECTED`）。`sockaddr_nfc` 是 16 字节 native 序布局：`sa_family`(偏移0) + 3×u32 `dev_idx`/`target_idx`/`nfc_protocol`（偏移 4/8/12，**中间有 2 字节 padding**，手工布局写错偏移会算出错 target_idx） | `rawsock.c` + 真实内核 strace 2026-08-08 |
| **TX**：`send` 的数据是**纯 NCI 消息**（无伪头）；`rawsock_sendmsg` 把用户字节入队 `rawsock_tx_work` → `nfc_data_exchange` → `nci_transceive`，内核包成 **NCI DATA 帧**（`conn_id=0` 静态 RF 连接）发给控制器 | `rawsock.c` + 真实内核（responder 在 `/dev/virtual_nci` 读到 `[00 00 04 20 00 01 01]`，2026-08-08） |
| **RX（SOCK_SEQPACKET 数据交换应答）**：内核投递 **`[0x00] + <NCI 数据载荷>`**——前置 **1 字节 NFC 头**（`NFC_HEADER_SIZE`=1，固定值 0x00，`rawsock_data_exchange_complete` 里 `skb_push(NFC_HEADER_SIZE)` 后 `data[0]=0`），**不是 2 字节伪头**；`nci_rx_data_packet` 先 `skb_pull(NCI_DATA_HDR_SIZE=3)` 剥掉 DATA 头，再把载荷经数据交换回调投给 socket | `rawsock.c`（本机 nfc.ko 反汇编）+ 真实内核实测收到 `[00, 40, 00, 03, 00, 10, 01]`（0x00 + CORE_RESET_RSP）2026-08-08 |
| **数据交换应答必须是 `MT=DATA` 帧**：`nci_rx_data_packet` 只对 `NCI_MT_DATA_PKT` 完成 pending 的数据交换；控制器回控制 RSP 会走 `nci_rsp_packet`，数据交换永远等不到 `nci_req_complete`，最终 `-ETIMEDOUT`（responder 回 `[40 00 03 00 10 01]` 时实测超时，回 `[00 00 06 40 00 03 00 10 01]` 才成功） | 真实内核 + `nci/core.c`/`ntf.c` 2026-08-08 |
| **2 字节伪头（`NFC_RAW_HEADER_SIZE`=2）只投给 `SOCK_RAW` 嗅探 socket**：`nfc_send_to_raw_sock`（`data[0]`=设备索引、`data[1]=(direction&0x01)|(payload_type<<1)`，bit0=方向、bit1–3=载荷类型）只遍历 `nfc_rawsockets` 列表；`rawsock_create` 只在 `sock->type == SOCK_RAW`（=3）时把 socket 加进该列表（本机 nfc.ko 反汇编核实）。**SOCK_SEQPACKET 数据面 socket 收不到伪头帧** | `rawsock.c`（`nfc_send_to_raw_sock`，本机反汇编）+ 真实内核（注入 DATA 帧只到 `nci_rx_data_packet`，从未队列到 SOCK_SEQPACKET socket）2026-08-08 |
| **`RF_INTF_ACTIVATED_NTF` 才完成 `nci_activate_target` 请求**：`RF_DISCOVER_SELECT_RSP`(status OK) 只记录状态，**不调 `nci_req_complete`**；必须再注入 `RF_INTF_ACTIVATED_NTF`（`nci_rf_intf_activated_ntf_packet` 末尾 `nci_req_complete`）connect 才返回成功，否则 `__nci_request` 5s 超时 `-ETIMEDOUT`（真实内核 dmesg：`nci_rf_disc_select_rsp_packet: status 0x0` 后 `wait_for_completion return 0`） | 真实内核 2026-08-08 |
| 载荷类型（伪头字节1 位 1–3）：`RAW_PAYLOAD_LLCP`=0、`NCI`=1、`HCI`=2、`DIGITAL`=3、`PROPRIETARY`=4；方向：`NFC_DIRECTION_RX`=0、`TX`=1 | `nfc.h` |
| NCI 核心把收到的**每个** NCI 帧（RSP/NTF/DATA）在 `nci_rx_work` 里投给 raw socket：`nfc_send_to_raw_sock(ndev->nfc_dev, skb, RAW_PAYLOAD_NCI, NFC_DIRECTION_TX)`（本机反汇编：`nci_rx_work` 对每个 skb 调用，payload_type=1、direction=0）——但只到 `nfc_rawsockets` 列表里的 SOCK_RAW 嗅探 socket | `nci/core.c`（本机 nci.ko 反汇编）+ `rawsock.c` 2026-08-08 |

### F3. NCI 消息头（主线 include/net/nfc/nci.h 逐字核实）

| 事实 | 出处 |
|---|---|
| **控制消息头 3 字节**：byte0=MT(位5–7)|PBF(位4)|GID(位0–3)；byte1=OID；byte2=PLEN（载荷长度） | `nci.h`（`struct nci_ctrl_hdr`、`nci_mt`/`nci_pbf`/`nci_opcode_gid`=掩码 0x0f/`nci_plen`） |
| **数据消息头 3 字节**：byte0=MT(位5–7)|PBF(位4)|ConnID(位0–3)；byte1=RFU；byte2=PLEN | `nci.h`（`struct nci_data_hdr`） |
| MT：`NCI_MT_DATA_PKT`=0x00、`CMD`=0x01、`RSP`=0x02、`NTF`=0x03 | `nci.h` |
| PBF：`NCI_PBF_LAST`=0x00、`CONT`=0x01；GID：`CORE`=0x0、`RF_MGMT`=0x1、`NFCEE_MGMT`=0x2、`PROPRIETARY`=0xf | `nci.h` |
| opcode = `(GID<<8)|OID`；`NCI_CTRL_HDR_SIZE`=3、`NCI_DATA_HDR_SIZE`=3 | `nci.h` |
| 大小限制：`NCI_MAX_PAYLOAD_SIZE`=255、`NCI_MAX_PACKET_SIZE`=258（3 字节头 + 255 载荷） | `nci.h` |
| 状态码：`NCI_STATUS_OK`=0x00、`REJECTED`=0x01、`RF_FRAME_CORRUPTED`=0x02、`FAILED`=0x03、`NOT_INITIALIZED`=0x04、`SYNTAX_ERROR`=0x05、`SEMANTIC_ERROR`=0x06、`UNKNOWN_GID/OID`=0x07/0x08、`INVALID_PARAM`=0x09、`MESSAGE_SIZE_EXCEEDED`=0x0a；`DISCOVERY_ALREADY_STARTED`=0xa0、`DISCOVERY_TARGET_ACTIVATION_FAILED`=0xa1、`DISCOVERY_TEAR_DOWN`=0xa2；`RF_TRANSMISSION/PROTOCOL/TIMEOUT_ERROR`=0xb0/0xb1/0xb2；`NFCEE_*`=0xc0–0xc3 | `nci.h` |

### F4. 核心/RF 命令与通知（`nci.h` 逐字核实）

| 事实 | 出处 |
|---|---|
| CORE（GID 0x0）：`CORE_RESET`(OID 0x00)、`CORE_INIT`(0x01)、`CORE_SET_CONFIG`(0x02)、`CORE_GET_CONFIG`(0x03)、`CORE_CONN_CREATE`(0x04)、`CORE_CONN_CLOSE`(0x05)；各自有 `_RSP`/`_NTF`（如 `CORE_RESET_RSP`、`CORE_CONN_CREDITS_NTF`(0x06)、`CORE_GENERIC_ERROR_NTF`(0x07)、`CORE_INTF_ERROR_NTF`(0x08)） | `nci.h` |
| RF（GID 0x1）：`RF_DISCOVER_MAP`(0x00)、`RF_DISCOVER`(0x03)、`RF_DISCOVER_SELECT`(0x04)、`RF_DEACTIVATE`(0x06)；通知：`RF_DISCOVER_NTF`(0x03)、`RF_INTF_ACTIVATED_NTF`(0x05)、`RF_DEACTIVATE_NTF`(0x06)、`RF_NFCEE_ACTION_NTF`(0x09) | `nci.h` |
| NFCEE（GID 0x2）：`NFCEE_DISCOVER`(0x00)、`NFCEE_MODE_SET`(0x01) 及 RSP/NTF | `nci.h` |
| 常量：RF 技术 `NFC_A_PASSIVE_POLL_MODE`=0x00、`NFC_B_PASSIVE_POLL_MODE`=0x01、`NFC_F_PASSIVE_POLL_MODE`=0x02 等；RF 协议 `RF_PROTOCOL_T1T`=0x01、`T2T`=0x02、`T3T`=0x03、`ISO_DEP`=0x04、`NFC_DEP`=0x05；位率 `106/212/424/848`=0x00–0x03 | `nci.h` |

### F5. 生态现状（Layer 1 边界核实）

| 事实 | 出处 |
|---|---|
| crates.io 的 `nfc`/`nfc1`/`nfc1-sys` 是 **libnfc（PC/SC 读卡器）** 绑定，与内核 `CONFIG_NFC` 子系统是两套东西 | crates.io 调查 |
| 内核 NFC 子系统无任何原生 Rust 机制层 → **A 类** | crates.io 调查 |

### F6. 内核自带 Virtual NCI Device（无真机也能测的真实内核路径 · 新发现 2026-08-08）

| 事实 | 出处 |
|---|---|
| 主线有 **`CONFIG_NFC_VIRTUAL_NCI`**（tristate "NCI device simulator driver"，依赖 `NFC_NCI`），驱动 `drivers/nfc/virtual_ncidev.c`，v5.12 起合入；内核自带的 NCI selftest（`tools/testing/selftests/nci/`）就是用它 | 主线源码 + 补丁归档 |
| 注册 misc 设备 **`/dev/virtual_nci`**（默认权限 root 读写；后续补丁收紧为 `S_IRUSR|S_IWUSR`） | `virtual_ncidev.c` |
| **open** `/dev/virtual_nci` → `nci_allocate_device(&virtual_nci_ops, VIRTUAL_NFC_PROTOCOLS, 0, 0)` + `nci_register_device(ndev)` → 一个真实注册的 NCI 设备出现在 `/sys/class/nfc/` 与 netlink 控制面；**close** → 注销；同一时刻只能开一个（重复 open 返回 `-EBUSY`） | `virtual_ncidev.c` |
| 宣告的协议掩码 `VIRTUAL_NFC_PROTOCOLS` = `JEWEL|MIFARE|FELICA|ISO14443|ISO14443_B|ISO15693`（**不含 NFC_DEP**） | `virtual_ncidev.c` |
| **write** `/dev/virtual_nci` → `nci_recv_frame(ndev, skb)`：用户模拟"控制器收到 NCI 帧"；**read** → 返回 NCI 核心要发给"控制器"的最后一帧（单帧缓冲，未读走前新帧会被丢弃，`virtual_nci_send` 返回 -1） | `virtual_ncidev.c` |
| **意义**：NCI 核心把收到的 NCI 帧处理后产生的通知（含 RF_DISCOVER_NTF 等）会投给 raw socket（`nfc_send_to_raw_sock`）→ **netlink 控制面 + NCI 核心状态机 + raw socket 数据面无需真机即可用真实内核验证**（详见 `PLAN.md` §4（第二档）） | `nci/core.c` + `virtual_ncidev.c` |

### F7. 内核自带 nfcsim 数字栈模拟器（控制面半真机验证 · 新发现 2026-08-08）

| 事实 | 出处 |
|---|---|
| 主线有 **`CONFIG_NFC_SIM`**（tristate "NFC hardware simulator driver"，依赖 `NFC_DIGITAL`），驱动 `drivers/nfc/nfcsim.c`；**加载即注册一对虚拟 NFC 设备 nfc0/nfc1**（`nfc_digital_register_device`，数字栈），两设备通过一对内存 link（link0/link1）互发 sk_buff | `nfcsim.c` |
| 只宣告 **`NFC_PROTO_NFC_DEP_MASK`**（NFC-DEP，NFC-A/NFC-F 技术）；能力 `NFC_DIGITAL_DRV_CAPS_IN_CRC|NFC_DIGITAL_DRV_CAPS_TG_CRC`（**initiator 与 target 两种模式都支持**） | `nfcsim.c` |
| 发送带 **3–10 ms 随机延迟**（`delay = 3 + (delay & 0x07)`） | `nfcsim.c` |
| **debugfs 错误注入**：`/sys/kernel/debug/nfcsim/nfc{idx}/dropframe`（u8，0664；**目录名是 nfc 设备名 `nfc%d`**，不是 "nfcsim%d"，`nfcsim_debugfs_init_dev`）——写入 N>0 后接下来 N 帧被丢弃并递减，用于真实触发超时/丢帧错误路径 | `nfcsim.c` |
| **意义（控制面）**：nfc0 `start_poll`（initiator）+ nfc1 `start_poll_target`（target 监听）→ 真实内核互发现 → nfc0 收到 `TARGETS_FOUND`（NFC-DEP target）；`activate_target`（NFC-DEP）/`deactivate_target`/`llc_get_params`（LLCP 参数）也可测——**覆盖 target 模式与 NFC-DEP，这是 virtual NCI（F6，不含 NFC_DEP）覆盖不了的**。⚠️ 实测修正（2026-08-08）：nfcsim 的 DEP 激活由数字栈 initiator 单侧完成（`digital_in_send_atr_req`，`digital_dep.c`），配对 TG 设备**不向用户态多播 `TM_ACTIVATED`**（独立 spy socket 同组订阅亦未收到）——`start_poll_target` 仅验证 TM listen 控制路径 | `nfcsim.c` + 数字栈 |
| **局限（数据面）**：nfcsim 是**数字栈设备、不是 NCI 控制器**——`nfc_send_to_raw_sock` 只被 NCI 设备（`nci/core.c`）调用，**AF_NFC raw socket（`NFC_SOCKPROTO_RAW`）在 nfcsim 上无流量**；NCI 数据面仍要靠 virtual NCI（F6）或真机 | `nci/core.c` + `rawsock.c` 核实 |
| **本机状态**：`CONFIG_NFC_SIM=m`，`nfcsim.ko` 已装（依赖 `nfc_digital.ko`），**有 root 即可 `modprobe nfcsim` 跑第二档控制面验证**（本会话无 root，`modprobe` 被拒：Operation not permitted） | 本机 `modinfo nfcsim` |

## 设计决策（已定，不要推翻重来）

1. **netlink 消息层与 linux-ipvs 同款**：`src/nl.rs` 复用 linux-ipvs 的设计（nlmsghdr/genlmsghdr/nlattr 纯函数编解码 + 预期字节单测）。两 crate 各自独立实现（v1 不抽共享模块），保持逻辑一致。
2. **控制面与数据面分离**：`Nfc`（netlink 控制面 + 事件）与 `NciSocket`（AF_NFC raw socket 数据面）是两个独立类型、两个独立 fd——机制清晰，也便于测试（一个可注入、一个可注入）。
3. **NCI 只做编解码、不做流程**：提供消息头编解码 + 常见命令/通知的类型化构造器与解析器（纯函数），**不替你编排 RF 发现流程**（何时 discover/select 是应用策略）；未知命令/通知降级为 Unknown 保留原文；载荷只保真透传不逐字段解释。
4. **RX 伪头必解析**：`recv` 返回 `RawFrame{device_index, direction, payload_type, data}`；`recv_nci` 在 `payload_type==NCI` 时再解析 NCI 头。伪头解析是纯函数，用合成字节测。
5. **多播事件订阅**：家族解析时读 `CTRL_ATTR_MCAST_GROUPS` 找到 "events" 组 id；订阅用 **`setsockopt(SOL_NETLINK, NETLINK_ADD_MEMBERSHIP, group_id)`**（第二档修正 2026-08-08：不能用 `bind(nl_groups = 1<<(id-1))`——GETFAMILY 交换已把 socket auto-bind（portid 已设），再 bind 会因 `nl_pid=0 != portid` 被 `-EINVAL` 拒绝；且 setsockopt 直接吃组 id，没有 32 组上限）；`events()` 非阻塞读（`EAGAIN`→空）。
6. **传输/收发可注入（不回避内核交互）**：netlink socket 与 raw socket 的创建/send/recv 抽成可注入边界；消息构建/解析全纯测，**成功路径与错误路径都在本机测**，只留最终 syscall 命中给真机。真实用法给 `no_run` doctest + 可选 example。
7. **破坏性操作显式**：`dev_down`/`stop_poll`/`deactivate_target`/`disable_se` 都是显式调用；RAII drop 里绝不隐式改变设备/轮询状态。
8. **零依赖核心**：netlink 层 + NCI 编解码零依赖；只用 `libc` + `std`；`default-features = false` 必须可构建。

## 正确性要点（实现时逐条验证）

- NCI 消息头：byte0 位域（MT 位5–7、PBF 位4、GID/ConnID 位0–3）——编码/解码都必须精确，`decode(encode(x))==x` 大范围测。
- RX 伪头：`data[1] = (direction&0x01) | (payload_type<<1)`——方向在 bit0、载荷类型在 bit1–3；`device_index` 可为 0xFF（无设备）；编码解码别弄反。
- 多播订阅：`nl_groups = 1 << (group_id - 1)`；bind 后才收事件；`EAGAIN` → 空事件列表。
- **家族解析**：`CTRL_CMD_GETFAMILY`（=3）+ `CTRL_ATTR_FAMILY_NAME`="nfc" → 读 `CTRL_ATTR_FAMILY_ID`（u16）、`CTRL_ATTR_VERSION`、`CTRL_ATTR_MCAST_GROUPS`（嵌套，每个 `CTRL_ATTR_MCAST_GRP_NAME` 字符串 + `CTRL_ATTR_MCAST_GRP_ID` u32）；"events" 组缺省时**显式报错**（如 `Error::MulticastGroupNotFound`），不静默。
- `START_POLL`：initiator 用 `NFC_ATTR_PROTOCOLS`（legacy 兼容）/`NFC_ATTR_IM_PROTOCOLS`，target 用 `NFC_ATTR_TM_PROTOCOLS`——**至少一个协议掩码**（都为 0 → 内核 `-EINVAL`）；`ProtocolSet` 提供 `empty`/`contains`/`iter`/`from_bits_truncate`，用户不碰裸 u32。
- `SE_IO` 是**异步请求-应答**：请求带 `SE_INDEX`+`SE_APDU`；回复是**同 socket 上另一条消息**（cmd=`NFC_CMD_SE_IO`=27、seq 匹配），从 `NFC_ATTR_SE_APDU` 取响应 APDU——`se_io()` 要发请求后同步等待匹配回复（超时策略由上层定，机制层给 `try_recv` 逃生舱）。
- `LLC_SDREQ`：`NFC_ATTR_LLC_SDP` 嵌套属性，每个子属性是 `{NFC_SDP_ATTR_URI(string), NFC_SDP_ATTR_SAP(u8)}`；回复事件 `NFC_EVENT_LLC_SDRES`（同形状）。
- `LLC_GET_PARAMS`/`LLC_SET_PARAMS`：LTO(u8)/RW(u8)/MIUX(u16)；**LTO 必须在 link up 前设**，否则内核返回 `-EINPROGRESS`；参数错 → `-EINVAL`（nfc.h 注释）→ 错误类型化透传。
- 属性解析容错：target 属性是**可选**的（不同协议有不同字段）——缺字段→`None`，未知字段→保留 raw，绝不整体失败。
- 事件类型化：`NFC_EVENT_*` 的 genlmsg cmd 值 → `NfcEvent` 枚举（命令/事件共用同一 cmd 空间，cmd 9–14/20/22–25 是事件）；未知事件降级 `Unknown` 保留原始属性。
- netlink 属性对齐：nla 必须 `NLA_ALIGN`（4 字节）、嵌套带 `NLA_F_NESTED`（与 linux-ipvs 同款坑）。
- 多部分消息：dump 的 `NLM_F_MULTI` + `NLMSG_DONE` + seq 匹配。
- NCI 状态码：响应/通知里的 status 字节映射到类型化 `NciStatus`（未知值保留原始 u8）。

## 实现交付清单（一次性完成）

> 本清单来自 linux-pstore 的完整实现与事后审查：实现时**一次性**完成以下各项，避免完成后再返工。

### A. 内核事实核实（实现前 · 最优先）

- [x] F1–F7 全部核实（2026-08-04 + 2026-08-08 补充 F6/F7 与清单 A）
- [x] 清单 A 的 5 项全部核实，见下方「清单 A 核实记录」——**直接用，不要再查**

### A+. 清单 A 核实记录（2026-08-08 · 对照 `net/nfc/netlink.c` 主线源码 + 本机 nfc.h 逐行核实）

> 本节把原「清单 A 剩余 5 项」的核实结论固定下来，新会话直接采用；若实现时发现与内核实际行为不符，**先改本节再动代码**（linux-pstore 教训）。

1. **`START_POLL` 属性**（`nfc_genl_start_poll`，主线 + 内核自带 selftest `tools/testing/selftests/nci/nci_dev.c` 双份核实）：
   - 请求 = `NFC_ATTR_DEVICE_INDEX`(u32) + 至少一个协议掩码属性；**现代主线（4.9+）同时接受三种**：`NFC_ATTR_PROTOCOLS`（**legacy，作为 initiator 协议，2012 年起保留向后兼容**——内核 selftest 的 `start_polling()` 用的就是它）、`NFC_ATTR_IM_PROTOCOLS`（initiator 轮询，4.9+）、`NFC_ATTR_TM_PROTOCOLS`（target/卡模拟监听，4.9+）。
   - 内核 `nfc_start_poll(dev, im_protocols, tm_protocols)`：`im_protocols==0 && tm_protocols==0` → `-EINVAL`；否则设置 `dev->poll_protocols=im_protocols`、`dev->listen_protocols=tm_protocols`；已 polling → `-EBUSY`；无 `start_poll` op → `-ENOTSUPP`；未注册 → `-ENODEV`。
   - 策略表：`NFC_ATTR_PROTOCOLS`/`NFC_ATTR_IM_PROTOCOLS`/`NFC_ATTR_TM_PROTOCOLS` 都是 `NLA_U32`。
   - → API 设计：`start_poll`（initiator）发 `NFC_ATTR_PROTOCOLS`（**全内核版本兼容，含旧内核**）；`start_poll_target`（TM）发 `NFC_ATTR_TM_PROTOCOLS`；`start_poll_both` 同时发两者（至少一个非空，用 `ProtocolSet` 保证）。
2. **`SE_IO` 形状**（`nfc_genl_se_io` + `nfc_se_io_cb`）：
   - 请求 = `NFC_ATTR_DEVICE_INDEX` + `NFC_ATTR_SE_INDEX`(u32) + `NFC_ATTR_SE_APDU`(二进制，用户发出的 APDU)。
   - 内核 `nfc_se_io` 是**异步**的：完成后回调 `nfc_se_io_cb` 发**另一条** genl 消息（cmd=`NFC_CMD_SE_IO`，带 `NFC_ATTR_DEVICE_INDEX`+`NFC_ATTR_SE_INDEX`+`NFC_ATTR_SE_APDU`）承载响应 APDU。
   - → `se_io()` = 发请求 + 在同一 socket 同步等 `NFC_CMD_SE_IO` 回复：优先 seq 匹配（unicast 语义），并兼容 seq=0（部分内核以多播/零 seq 投递）与 dev/se-index 匹配；`recv_raw` 逃生舱留给上层异步。
3. **`LLC_SDREQ`**（`nfc_genl_llc_sdreq`）：
   - 请求 = `NFC_ATTR_DEVICE_INDEX` + `NFC_ATTR_LLC_SDP`（**嵌套**，`nla_for_each_nested`）；每个子属性是 `{NFC_SDP_ATTR_URI(string), NFC_SDP_ATTR_SAP(u8)}`。
   - 回复事件 = `NFC_EVENT_LLC_SDRES`（cmd=20），载荷同形状（LLC_SDP 嵌套 URI/SAP 列表）。
   - → API 提供 `llc_sdreq(dev, uri, sap)` 单条构造 + `NfcEvent::LlcSdres` 解析。
4. **`TM_ACTIVATED` 载荷**（`nfc_genl_tm_activated`）：
   - 事件消息 = `NFC_ATTR_DEVICE_INDEX`(u32) + `NFC_ATTR_TM_PROTOCOLS`(u32)（target 模式激活时的协议掩码）。
   - → `NfcEvent::TmActivated(dev, ProtocolSet)`。
6. **附带核实（实现时补充）**：① `SE_ADDED`/`SE_REMOVED`/`SE_CONNECTIVITY`/`SE_TRANSACTION` 事件的 SE 索引属性是 `NFC_ATTR_SE_INDEX`(21)，而 `GET_SE` dump 的索引属性是 `NFC_ATTR_SE`(18)——两者不同，解析器分别处理；② `LLC_SDREQ`/`LLC_SDRES` 的 URI 属性按 `nla_len` 长度传递（内核 `nfc_llc_build_sdreq_tlv` 不依赖 NUL 结尾），机制层不附加 NUL；③ 所有同步命令请求带 `NLM_F_ACK`（内核 doit 成功无数据回复时只有 ACK 才回信，否则同步等待会挂起）；`GETFAMILY` 回复的 genl 头 version 是 controller 的(2)，家族版本应从 `CTRL_ATTR_VERSION` 读；④ `Nfc::as_fd` 返回 `Option`（注入传输无 fd）。
5. **多播组 id 获取**：
   - `CTRL_CMD_GETFAMILY`(=3) + `CTRL_ATTR_FAMILY_NAME`="nfc"；回复读 `CTRL_ATTR_FAMILY_ID`(u16)=nfc 家族 id、`CTRL_ATTR_VERSION`(=1)、`CTRL_ATTR_MCAST_GROUPS`(=7, 嵌套)。
   - 每个多播组子属性：`CTRL_ATTR_MCAST_GRP_NAME`(=1, 字符串) + `CTRL_ATTR_MCAST_GRP_ID`(=2, u32)。
   - 找 name=="events" 的组，取其 id；订阅时 `nl_groups = 1 << (id - 1)`。
   - → `Nfc::new()` 里完成"建 socket → GETFAMILY → 解析 → bind 订阅"整条链，全部走注入边界可测。
6. **附带核实**：`NFC_EVENT_LLC_SDRES` 是命令空间里的**事件**（cmd=20）；命令/事件共用一个 `enum nfc_commands` 编号空间，`NfcEvent` 枚举与 `NFC_CMD_*` 常量映射时注意"9–14、20、22–25 是事件"。

### B. API 文档（随实现一起写）

- [ ] `#![warn(missing_docs)]` 常驻；每个公开 API 有可运行 doctest（用合成数据/注入传输，不碰真实设备）。
- [ ] 类型化错误：`NfcError`/`NciError` 每个变体有字段文档；`Display` / `Error::source` 链完整；netlink 错误（家族不存在 / EPERM / EINVAL / EINPROGRESS / EBUSY / ENODEV / ENETDOWN 等）全部类型化透传。
- [ ] `no_run` doctest + 可选 `examples/`（枚举设备、订阅事件、virtual_nci 冒烟）在 CI 的 `cargo test` 中编译运行；真实硬件用法用 `no_run`（仍编译校验）。
- [ ] README 只写总览 + 一个主示例；用法细节由各 API 的 doctest 承载。

### C. 测试覆盖

- [ ] 单元测试覆盖解析/编解码的每条分支（含容错分支）。
- [ ] 集成测试覆盖公开 API 的 happy path + **每个错误变体**（家族不存在 / EPERM / 非法属性 / 无设备 / NCI 状态错误）。
- [ ] 系统相关分支可测：消息层纯测（预期字节）；NCI 编解码纯测（合成帧，`decode(encode(x))==x`）；RX 伪头解析纯测；netlink/raw socket 传输注入测成功与错误；多播订阅用假组 id 注入。
- [ ] 特性矩阵：`cargo test`（默认）与 `cargo test --no-default-features` 都绿。
- [ ] 本项目测试重点：NCI 头位域往返；伪头方向/载荷类型位；`START_POLL` 三种 API 的属性字节；`SE_IO` 请求/回复两条消息的形状；`LLC_SDREQ` 嵌套属性；target 可选属性容错；事件枚举降级。

### D. 仓库卫生（对齐 fanotify-fid 约定）

- [ ] `Cargo.lock` 不提交（库 crate），加入 `.gitignore`（含 `/target`、编辑器杂项）。
- [ ] DESIGN.md 是过程文件：README 不引用、Cargo.toml 的 `include` 不含 DESIGN.md（**当前仓库这两处都还没改，实现时必须改**）。
- [ ] LICENSE 文本对齐同系列：MIT 全文 + 版权行 `Copyright (c) 2026 <crate> contributors`（用 "contributors" 而非个人名；**当前仓库是个人名，必须改**）。只要求文本内容一致，行尾格式（LF/CRLF）不做要求。
- [ ] CI（`.github/workflows/ci.yml`）：test（特性矩阵）/ fmt / clippy / doc 四 job，`RUSTFLAGS="-D warnings"`（**当前仓库没有 CI，必须新建**）。
- [ ] 提交前本地全绿：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`。

### E. 特性设计

- [ ] 可选依赖用 feature 门控、默认开启；`default-features = false` 必须能零依赖构建（核心只用 `libc` + `std`）。
- [ ] 特性矩阵进 CI（默认 + 无默认）。

## 参考

- 本机 UAPI 头：`/usr/include/linux/nfc.h`、`genetlink.h`、`netlink.h`（内核 7.1.5，逐字核实）。
- 主线内核（v6.1，已下载核对）：`net/nfc/rawsock.c`、`net/nfc/nci/core.c`、`include/net/nfc/nci.h`；主线 `drivers/nfc/virtual_ncidev.c`（F6）、`drivers/nfc/nfcsim.c`（F7）。
- 内核文档：`Documentation/networking/nfc.rst`（如有）。
- 生态：`nfc1`/`nfc1-sys`（libnfc 绑定，明确无关）、`industrial-io`（FFI 绑定 Layer 1 参照）。
- 对标：`fanotify-fid` 的"与既有库分工、不重复造轮子、政策留白"；`linux-ipvs` 的 netlink 消息层同款设计。

## 实现前核实结论（已完成 · 2026-08-04 / 2026-08-08）

> 本节是本项目开工前的调查结论，供新会话直接使用，避免重新调查。

### 环境约束（本机验证）

- 本机无 `/dev/nfc*`、无 `/sys/class/nfc`、无 NFC 硬件、无 root、无 sudo。
- **结论**：实现与测试**不能依赖真实 NFC 内核交互**。全部走可注入路径：netlink 消息层纯测、NCI 编解码纯测（合成帧）、RX 伪头解析纯测、传输注入模拟成功/错误。真实设备验证留给有硬件的用户（`no_run` doctest + example）。
- **补充（2026-08-08）**：本机内核已把两条半真机路径编成模块——`CONFIG_NFC_SIM=m`（`nfcsim.ko`，控制面验证）与 `CONFIG_NFC_VIRTUAL_NCI=m`（`virtual_ncidev.ko`，NCI 数据面验证）——**有 root 即可 `modprobe` 加载，用真实内核验证 netlink 控制面 + NCI 核心 + raw socket 数据面**（见 F6/F7 与 `PLAN.md` §4（第二档））；本会话无 root，只能 `modprobe -n -v` 干跑验证依赖关系。这是本项目"无真机也能做的真实内核级测试"路径。
- 本机有 `/usr/include/linux/nfc.h`、`genetlink.h`、`netlink.h`（内核 7.1.5）；已额外抓取主线 `rawsock.c`/`nci.h`/`virtual_ncidev.c` 核对——**事实已逐字核实**。

### 已核实结论速查

- 控制面：Generic Netlink 家族 "nfc" v1，多播组 "events"；命令=设备/target/SE/LLC/vendor；**无 NFC_CMD_NCI_***；命令/事件共用 `enum nfc_commands` 编号空间（0–30）。
- 数据面：`AF_NFC` + `NFC_SOCKPROTO_RAW`；TX 纯 NCI 字节；RX 2 字节伪头（索引 + 方向 bit0/载荷类型 bit1–3）；`RAW_PAYLOAD_NCI`=1。
- 半真机验证（F6/F7）：`nfcsim`（数字栈，控制面 + TM/NFC-DEP + debugfs 错误注入）与 `virtual_ncidev`（NCI 控制器，控制面 + raw socket 数据面）两条互补路径，**本机均以模块形式内置**（`CONFIG_NFC_SIM=m`、`CONFIG_NFC_VIRTUAL_NCI=m`，需 root 加载）。
- NCI 头：3 字节（MT/PBF/GID/OID/PLEN 或 ConnID）；MT 0=Data/1=CMD/2=RSP/3=NTF；GID CORE/RF_MGMT/NFCEE_MGMT/PROP。
- 关键修正：**旧草案假设"NFC_CMD_NCI_* netlink 命令"是错的**——主线不存在，NCI 走 raw socket。本 DESIGN 已按核实后事实重写。
- **清单 A 已全部核实（2026-08-08）**：见「清单 A 核实记录」5 项 + F6/F7，**不再有待核实项**。

### 已定的 API 决策（不要推翻）

- 见"设计决策"1–8：控制面/数据面分离；NCI 只编解码不做流程；RX 伪头必解析；多播订阅；传输可注入；破坏性显式；零依赖核心。
- 模块划分：nl / ctrl / device / rawsock / nci / error。

### 开工第一天必须做的（其余见清单 A）

1. 通读本 DESIGN.md 全文 + 同目录 `AGENTS.md`（特别注意"关键修正"段与 F6/F7）。
2. **清单 A 已核实，直接采用**（见「清单 A 核实记录」），不需要再查内核。
3. 从 `src/nl.rs`（消息层）与 `src/nci.rs`（NCI 编解码，纯函数）起步，再 ctrl（家族/多播）→ rawsock（伪头）→ device；每个模块边写边补单元测试，开工第一件事就是建合成 fixture（预期 netlink 字节、NCI 全变体帧、伪头全位组合）。
4. 全部绿后一次性写入正式目录并单次提交（`--amend` 合并后续修改）。
