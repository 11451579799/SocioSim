# SocioSim 3D / WebGL 视觉升级交接文档（致 3D Agent）

本交接文档专供负责 **Three.js / WebGL2 / Deck.gl / Canvas** 空间与动力学场景升级的 3D Agent 使用。2D 工作台、设计系统与数据可视化已按照 [DESIGN.md](file:///d:/DevEnvironment/project/socio-sim-native/DESIGN.md) 完成升级，**3D 场景源文件本轮未作任何修改**，交由你按以下审美标准与物理可读性原则独立精雕。

---

## 1. 审美基调与配色契约（必须严格遵守）

参考 [DESIGN.md](file:///d:/DevEnvironment/project/socio-sim-native/DESIGN.md)，所有 3D 场景必须服务于**「信息可读性第一、克制而不廉价」**的瑞士计量经济学精密仪器感（Awwwards / FWA 工程克制美学，禁止赛博霓虹泛滥与纯黑 `#000000`）：

- **Obsidian（深色，默认）**：
  - 画布与底床：`#141210` / `#13110E`（面板表面 `#1C1915`，线条 `#302A22` / `#4A4034`）
  - 主强调（铜琥珀）：`#F09A60`（辅助黄铜 `#E5BC74`）
  - 文本与刻度：`#F5EBDA` / `#BFB19D`
  - 语义状态：正向/充裕 `#83C6AC`、警示/超负荷 `#FF9586`、蓝 `#82AEDD`、紫 `#B8A4EC`
- **Daylight（浅色，Archival Porcelain）**：
  - 画布与底床：`#F0E9DC` / `#EBE3D4`（面板表面 `#FCF8F0`，线条 `#CFC1AE` / `#AC9B85`）
  - 主强调（赤陶铜）：`#9E4627`（辅助 `#8F5E1E`）
  - 文本与刻度：`#251E18` / `#63574A`
  - 语义状态：正向 `#216650`、负向 `#A23729`、蓝 `#315D92`、紫 `#654A91`

---

## 2. 不可破坏的行为与可访问性底线

1. **五区物流节点选择保持相机静止**：在 `SpatialMap.tsx` 与 `spatial-scene.ts` 中，用户点选任意区域枢纽时，**节点、相机视角和引导标签必须停在原位**，仅更新高亮与侧栏读数；仅当用户主动点击「聚焦」按钮时才平移/聚焦相机（见 [frontend-handoff-2026-12-03.md](file:///d:/DevEnvironment/project/socio-sim-native/docs/frontend-handoff-2026-12-03.md)）。
2. **`prefers-reduced-motion: reduce`**：系统开启减少动态效果时，禁止持续旋转、脉动或相机飞跃动画，需立即呈现稳定静止帧并保留拖拽/点击/数值检查交互。
3. **WebGL 资源与帧率治理**：像素比上限 `Math.min(window.devicePixelRatio, 2)`，所有 `BufferGeometry` / `Material` / `Texture` 在组件卸载或重建时必须 `dispose()`；处理 `webglcontextlost` 并提供优雅降级提示；保持 60fps 交互流畅度。
4. **零纯黑与零过曝 Bloom**：禁止使用无节制的后期泛光掩盖坐标轴、数值标签或拓扑连线。

---

## 3. 分场景升级蓝图（按优先级排列）

### 3.1 物流空间拓扑：`frontend/src/views/spatial-scene.ts` & `spatial-terrain.ts`
- **目标**：把「地形浮雕 + 6 条物流弧线」从静态展示升级为**可感知方向与拥堵压力的精密测绘台**。
- **具体建议**：
  1. **等高线着色与微高差阴影**：在地形材质/Shader 中加入基于高程的柔和等高线明暗台阶（Contour Banding），在 Obsidian 下保持深橄榄暖灰低对比底图，在 Daylight 下呈现羊皮纸地图刻蚀感，确保前景弧线永远高对比可读。
  2. **物流弧线方向脉冲与负荷编码**：利用现有的 `routeVertex` / `routeFragment` 自定义 Shader，让每条走廊弧线按真实 `load_ratio` 驱动单向微粒脉冲速度与宽度（`<55%` 稳态青绿、`55–85%` 警戒琥珀、`>=85%` 拥堵珊瑚红），使货物流向（`from_idx -> to_idx`）无需看右侧文字即可一目了然。
  3. **枢纽基座刻度柱**：在 5 个区域枢纽处使用带垂直投影落线与基准圆环的精密标柱（Elevation Pin），与左侧地形通过清晰的落脚光圈锚定，避免悬浮错觉。

### 3.2 非线性相空间仪：`frontend/src/views/ChaosPhaseScene.ts`
- **目标**：让 3D 相轨迹不仅「能转」，还能直观传递**时间演化方向、速度与吸引域稳定性**。
- **具体建议**：
  1. **渐变变细轨迹带（Time-Tapered Ribbon / Velocity Cue）**：利用顶点颜色与线宽/不透明度梯度区分历史尾迹（低不透明度暖灰/铜）与当前前沿（高饱和琥珀/青），并在当前游标点（`tracer`）处添加切向速度短矢量箭头，直观反映相点是在慢速盘旋还是高速发散。
  2. **Lyapunov 吸引域底面投影增强**：在 `createBasin` 平面栅格上叠加细微经纬基准线与当前相点垂直落线（Drop-line to Basin），让三维空间点与底部 Lyapunov 稳定性热区建立精确的垂直坐标投影关系。
  3. **轴向投影切换丝滑过渡**：在 `perspective` / `xy` / `xz` / `yz` 相机切换时，对正交相机四元数与缩放做阻尼插值（`reduced-motion` 下直接切入）。

### 3.3 中观双边传染网络：`frontend/src/views/ContagionScene.ts`
- **目标**：让三层网络（供应网络 `y=3.6`、商业信用 `y=0`、银行信用与同业清算 `y=-3.6`）的**跨层传染因果链**在 3D 中立体呈现。
- **具体建议**：
  1. **精密基准玻璃层板（Datum Planes）**：在三层 `y` 高度加入极克制的半透明线框/角标层板及文字锚点，强化三层空间分隔，消除节点在斜视角下的前后层混淆。
  2. **跨层垂直因果光束**：当用户选中某个事件或主体（`actorId` / `trail`）时，仅针对受影响节点绘制贯穿 `Supply -> Trade Credit -> Bank Credit` 的垂直投影连接线，把「断供 → 应收账款逾期 → 银行减值」的因果穿透直接连成一条空间纵线。
  3. **时序传染波纹**：在 `stepIdx` 推进或回放时，对当步触发事件（`CreditTightened`、`BankImpaired`）的节点施加一次性的克制扩散圆环（Ring Pulse），避免全图同时闪烁。

### 3.4 全屏开场参数曲面：`frontend/src/components/SplashManifold.ts`
- **目标**：保持当前极佳的 ASCII + 参数曲面气质，仅微调暗部对比与交互阻尼。
- **具体建议**：
  1. 对照 [DESIGN.md](file:///d:/DevEnvironment/project/socio-sim-native/DESIGN.md) 中的 `#141210` / `#F09A60` 检验暗角和波形脉冲对比度，确保左侧标题区（`SocioSim.`）在任意屏幕宽高比下文字与右侧曲面始终保持干净负空间，不发生字符重叠遮挡。
  2. 为鼠标拖拽旋转增加更细腻的惯性衰减，点击脉冲波纹保持 60fps 且支持高 DPI 清晰度。

---

## 4. 3D Agent 交付验收清单

- [ ] Obsidian 与 Daylight 双主题下，所有 3D 元素与底面均有足够对比度，无 `#000000` 纯黑与过曝泛光。
- [ ] 在 `3 空间与消融` 点选东南沿海或其它枢纽时，相机、节点位置与标签保持原地不动，仅点击「聚焦」才移动视角。
- [ ] 开启系统 `prefers-reduced-motion: reduce` 时无连续动画，所有检查器与滑块功能完整可用。
- [ ] 在 `frontend/` 下运行 `npx tsc --noEmit` 与 `npm run build` 均以退出码 `0` 通过，并在浏览器控制台零 WebGL / 运行时报错。
