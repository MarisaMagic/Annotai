# 标注与原生项目入口统一

用户已明确要求按原生添加项目流程重构，并要求独立review。本规格落实已确认的六点流程，不另开产品选型。

1. 原生添加/打开项目选择工作区；标注面板不再接受另一个workspace_root。绑定固定server/session/directory，与Agent查询工具同根。
2. 打开标注时只读探测当前项目；存在则加载，缺失显示「在当前项目启用标注」，明确点击才创建。正常流程不询问管理目录；高级设置可保留alternate目录，并与Agent共享选择。
3. 原生添加项目落入draft，宿主side panel仅支持session。使用既有`new-session.composer.after`扩展，点击开始标注创建同目录空会话（POST session.create，不发送prompt/调用模型），再打开面板。已有会话无需此步。保留原生draft输入内容。
4. 示例从原生项目入口打开/新建会话，不得在A会话右侧加载B目录。普通项目不自动创建标注数据或扫描所有文件。
5. 每次异步操作固定route/root/management/project身份；切换项目/会话不丢失pending/unknown草稿，不驱逐active手势。重回同会话可解决原草稿；后台完成不能改变另一个会话。超缓存预算拒绝而非丢弃。
6. advanced管理位置只影响当前workspace，不放宽core身份/人工保护；Agent仍固定默认Agent桥接，不从GUI借Human权限。只读remote/非private明确不可用，不在本机误操作remote路径。

验收：原生项目草稿入口→同项目空会话→无路径弹窗自动加载；未启用只读→点击启用→加图画框；A/B项目切换及失败草稿；alternate持久化选择与Agent默认打开一致；真实原生工具callback同根。测试在外层，desktop不加测试。保留已确认A布局，不增加常驻服务、依赖、模型或凭据操作。
