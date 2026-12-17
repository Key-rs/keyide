//! 设置目录：工具（含“数据库”子组）（P7.1）。

use super::catalog::{group, leaf};
use super::tree::TreeNode;

const DESC_TOOLS: &str =
    "配置与第三方应用程序的集成，指定 SSH 终端连接设置，管理服务器证书和任务，配置图表布局等";
const DESC_DATABASE: &str = "指定查询文件行为，配置数据视图和提取选项。在 SQL 查询中添加自定义形参模式，并为文件指定 SQL 方言映射。";

pub(super) fn tools() -> TreeNode {
    group(
        "group.tools",
        "工具",
        DESC_TOOLS,
        vec![
            leaf("tools.trusted-domains", "受信任的域"),
            leaf("tools.screen-forwarding", "屏幕转发"),
            leaf("tools.ssh-agent-forwarding", "SSH 代理转发"),
            leaf("tools.ai-assistant", "AI Assistant"),
            leaf("tools.csv-formats", "CSV 格式"),
            leaf("tools.features-trainer", "Features Trainer"),
            leaf("tools.http-client", "HTTP 客户端"),
            leaf("tools.rsync", "Rsync"),
            leaf("tools.ssh-console", "SSH 终端"),
            leaf("tools.ssh-config", "SSH 配置"),
            leaf("tools.web-browsers", "Web 浏览器和预览"),
            leaf("tools.xpath", "XPath 查看器"),
            leaf("tools.actions-on-save", "保存时的操作"),
            leaf("tools.feature-suggester", "功能建议程序"),
            leaf("tools.startup-tasks", "启动任务"),
            leaf("tools.diagrams", "图表"),
            leaf("tools.external-tools", "外部工具"),
            leaf("tools.diff-merge", "差异与合并"),
            leaf("tools.terminal", "终端"),
            leaf("tools.remote-external-tools", "远程 SSH 外部工具"),
            group(
                "group.tools.database",
                "数据库",
                DESC_DATABASE,
                vec![
                    group(
                        "database.query-execution",
                        "查询执行",
                        "配置 SQL 查询执行、输出结果与用户形参。",
                        vec![
                            leaf("database.query-execution.results", "输出和结果"),
                            leaf("database.query-execution.params", "用户形参"),
                        ],
                    ),
                    leaf("database.explorer", "数据库资源管理器"),
                    leaf("database.data-views", "数据编辑器和查看器"),
                    leaf("database.ai-tools", "AI 工具"),
                    leaf("database.query-files", "查询文件和控制台"),
                    leaf("database.other", "其他"),
                ],
            ),
        ],
    )
}
