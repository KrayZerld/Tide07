# M3a 原生接口对接

只在 `:vpn` 进程加载 NativeConcordBridge。Kotlin 由工作线程调用同步 JNI，串行处理生命周期和配置写入。回调对象的方法需保留 JVM 名称和签名，避免 R8 混淆。

1. `nativeSetSecretStore(store: Any?): Int`、`nativeSetEventListener(listener: Any?): Int` 返回 0 表示已注册，-1 表示失败，传 null 注销。注册仅建立全局引用，方法在回调时解析。
2. store 提供 `getSecret(key: String): String?`、`setSecret(key: String, value: String): Boolean`、`deleteSecret(key: String): Boolean`。密钥名为 `profile_url:<id>`。删除不存在的项建议按成功处理。在 bootstrap 前注入，便于迁移旧 URL。索引 url 存放密钥引用，摘要 hasUrl 只表示有引用。未注入时，新 URL 仅留内存，重新 bootstrap 或进程重启后须重新导入。
3. `nativeDispatch(commandJson: String): String` 先传 `{"cmd":"bootstrap","dataDir":"…","sdkInt":35,"appVersion":"…"}`。dataDir 取应用私有绝对目录。准备 Geo 资源后调用 `nativeStartCore(snapshot.concordHome, sdkInt)`。CoreReady 只表示控制器就绪，stats.sessionActive 表示 RPC 会话存在。
4. 导入或选择订阅，执行 compileAndApply。按需 nativeStartStandby。建立 VPN 时先 nativeSetVpnHost，再 nativeStartTun。detachFd 后由 Rust 接管，失败时 Kotlin 也不能再次关闭。停止和启动失败后的清理均调用 nativeStopTun，确认 ok 后才允许重新启动。清理遇到 CONFLICT 要等待在途写操作结束并重试。Faulted 下若会话丢失，可先 nativeStartCore 重连再重试停止。
5. 原 nativeApplyYaml 仅用于 M0。M3b 使用 compileAndApply 建立可回滚的 active.yaml。只有 Standby / Running 下的配置写入会自动热重载。在运行时删除最后一个有效订阅或禁用所有池成员会因无法编译被拒绝，需先停止。

## 命令表

请求为带 cmd 的扁平对象，成功返回 `{"ok":true,"data":…}`，失败返回 `{"ok":false,"code":"…","error":"…"}`。问号表示可选。单次请求与响应上限 192 KiB UTF-8，元数据上限 128 KiB。过大的非分页返回会收到 INVALID_INPUT。

| cmd | 字段 | data |
| --- | --- | --- |
| bootstrap | dataDir, sdkInt, appVersion? | 快照 |
| snapshot | | 快照 |
| importSubscription | url, name? | 快照 |
| refreshSubscription / deleteSubscription / selectProfile | id | 快照 |
| setPoolMode / setIpv6 | enabled | 快照 |
| setProfilePoolEnabled | id, enabled | 快照 |
| setMode | mode 为 rule、direct 或 global | 快照 |
| setPersonalRules | directRules, proxyRules 字符串数组 | 快照 |
| compileAndApply | | activeYamlPath |
| compileActiveYaml | | 兼容字段 activeYamlPath 指向未应用的 candidate.yaml |
| getProxyGroups | | Concord proxy.groups 返回值 |
| selectProxyNode | group, node | Concord proxy.select 返回值 |
| startDelayTest | group?, url?, timeoutMs? | runId，默认 2500 ms，范围 100–30000 |
| cancelDelayTest | runId? | cancelled，省略则取消当前任务 |
| getConnections | offset?, limit?, query? | items, offset, total, totalCount, truncated |
| closeConnection / closeAllConnections | 前者传 id | Concord connection.close 返回值 |
| getLogs | limit?, after? | items 数组含 seq、entry，latestSeq 为最新序号 |
| networkUpdate | dnsServers 为 IP 数组，interfaceChanged 为布尔值 | Concord network.update 返回值 |
| getServicePresets / probeExitIp / probeServices | | 预设数组、{viaTunnel,info} 或探测结果 |
| getGeoStatus / checkAndUpdateGeo | | Geo 状态，关注 pendingRestart |

连接缓存最多 2000 条，搜索不区分大小写。total 是缓存中的匹配数，totalCount 是未筛选估计总数。默认 50 条，最多 200 条，下一页偏移累加实际返回数量。日志保留最近 300 条，默认 100 条，after 按排他序号向前读取，续读传最后一条实际收到的 seq。单条超过 8 KiB 的日志和连接不入缓存。

## 事件

listener 提供 `onCoreEvent(topic: String, payloadJson: String): Unit`。在独立线程回调，尽快转交 Kotlin 队列。注销不会中断已经开始的回调。

| topic | payload |
| --- | --- |
| state | 最新快照，可能合并中间态。按 revision 去重，重连后主动拉 snapshot |
| traffic | 每秒合并的最新 Concord 样本 |
| delay_batch | runId, items, done, error?。每批最多 32 条，约 200 ms 刷新。新任务替换旧任务，取消后无需等待 done |
| error | error 字符串。命令是否完成以同步返回值为准 |

快照含 phase、revision、lastError、activeInterception、engineStatus、settings、profiles、geo、traffic、stats 等。Running 时 activeInterception.kind 为 androidTun，generation 标识本次 TUN。日志、配置文件、订阅密钥及回调内容应留在受信任的应用边界内。
