# SocioSim 前端交接

给下一位接手前端的 Agent。先从下列使用场景和数据契约推导方案。现有前端是可运行的起点，可以保留、拆改或替换实现。用户希望重新推导前端，已有页面结构与交互实现仅用于定位。

## 用户仍需完成的操作

- 全屏欢迎页才是用户指的 Hero（第二张参考图，显示 SocioSim、参数曲面和「进入工作台」）。ASCII 艺术放在这里。工作台的 GDP 是真实月报数据，需要可读的数值和常规趋势图。参考截图中的页面文字不构成另外的需求。
- 工作台使用自己的滚动区。下滚收起顶栏，反向上滚或回到顶部时展开，手动和键盘也能操作。收展引起的高度变化不能反复触发切换。
- 五区物流拓扑点选东南沿海制造贸易区或其他枢纽时，节点、相机和标签停在原位，读数与高亮更新。用户主动点「聚焦」时才移动到选中对象。
- 悬停、键盘聚焦时能看出预览外壳与内容的响应，触屏能点击展开，开启减少动态效果的系统设置仍可完整操作。正文、控件、数据和辅助说明需要能直接读清。
- 信贷面板缺少当月数据时给出具体下一步。启用授信时可前进一期，未启用时直接打开并聚焦银行工资授信设置。跳转本身不提交规则、不重建世界。

## 正常入口与数据契约

- **欢迎页与工作台**。React 入口在 `frontend/src/App.tsx`，实际滚动容器为 `.workbench-stage`。欢迎页和开场曲面在 `frontend/src/components/Splash.tsx`、`SplashManifold.ts`，各工作台的月报摘要在 `WorkbenchHeading.tsx`。Cockpit 信贷/政策锚在 `views/Cockpit.tsx`，预览在 `views/CockpitPreviews.tsx`，物流拓扑在 `views/SpatialMap.tsx` 和 `views/spatial-scene.ts`。
- **经济闭合、分配制度和政策分开**。在 `frontend/src/views/Chaos.tsx` 用 `POST /api/physics/school {school}` 选择学派，或用 `POST /api/physics {physics}` 手调世界物理。授信设置当前定位到 `#chaos-credit-rules`，开关是 `world_physics.asset_based_payroll_credit`，当月实绩来自 `latest_report.payroll_credit`。分配制度独立用 `POST /api/institutions {institutions:{collective_rent_sharing}}` 保存，金额是分红而非工资。Cockpit 的「制度参考锚点」用 `POST /api/anchor {anchor}` 装载政策草案，选中态读 `active_policy_anchor`。不带 suite 的重建沿用当前规则。旧套件和旧学派模板的 React 选择入口已经移除，后端兼容入口仍在。
- **AI 提供方**。Arena 的设置面板在 `frontend/src/views/AiProviderSettings.tsx`，决策与接管在 `Arena.tsx`、`AiTakeover.tsx`。`GET /api/ai/provider` 返回 `base_url`、`model`、`has_api_key`、`configured`。同路径 POST 应用 URL、模型和可选 `api_key`。规范化 Base URL 相同时，省略密钥或提交空字符串会保留当前密钥。更改 Base URL 会清除旧密钥，也可以随请求提交新密钥。`null` 明确清除密钥。现有页面的空密钥提示待补充同地址条件。配置驻留服务进程内存，修改从下一次请求生效。前端密码框提交后清空，密钥不回显、不进浏览器持久存储。普通决策和流式接管使用当前配置，不再预填特定供应商或模型。
- **Arena 结果**。`POST /api/arena` 从请求时的当前世界分支对照，面板上的「当前」和「结果」是不同读数。结果顶级 `context` 固定本轮世界种子、起点月、物理、经济学派、分配制度、冲击及其时间；曲线首个绝对月为 `start_tick + 1`。在后续推进或改物理后仍用该冻结上下文标识既有图表，不把新世界读数贴到旧结果。较旧的无上下文响应可展示曲线，同时说明无法确认开局。前端类型/API 在 `frontend/src/lib/types.ts`、`api.ts`。

## 已验证与待核对

- 已完成 `tsc --noEmit` 和最后一次 Vite 生产构建，退出码均为 0，Vite 生成了 `frontend/dist`。后端隔离烟测由另一位 Agent 执行。
- 本轮没有完成浏览器交互复核。内建浏览器不可用，已有的 Edge 窗口最小化，工具返回时隔离服务窗口已结束。没有打开新页面，也没有自启服务。顶栏滚动的实际收展、物流节点点选前后几何、窄屏与减少动态效果、以及提供方表单和 Arena 标签的浏览器联动均留待接手后按需要核对。
