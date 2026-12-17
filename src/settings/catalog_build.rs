//! 设置目录：构建、执行、部署（P7.1）。

use super::catalog::{group, leaf, live};
use super::tree::{NodeKind, TreeNode};

const DESC_BUILD: &str = "配置项目执行设置，设置部署选项并自定义调试器行为";
const DESC_RUN: &str =
    "编辑当前活动运行配置的名称、程序、参数与工作目录，保存后写入项目设置并刷新 RunRuntime。";
const DESC_DEBUG: &str =
    "配置调试适配器（DAP）的命令、参数与环境变量，保存后写入工程设置并重载当前调试会话。";
const DESC_TEST: &str =
    "配置测试命令的名称、程序、参数与工作目录，保存后写入工程设置并重新发现测试套件。";

pub(super) fn build() -> TreeNode {
    group(
        "group.build",
        "构建、执行、部署",
        DESC_BUILD,
        vec![
            live(
                "run",
                "运行配置",
                DESC_RUN,
                NodeKind::Run,
                "run 运行 配置 程序 python 执行",
            ),
            live(
                "debug",
                "调试适配器",
                DESC_DEBUG,
                NodeKind::Debug,
                "debug 调试 调试器 dap gdb lldb 适配器",
            ),
            live(
                "test",
                "测试命令",
                DESC_TEST,
                NodeKind::Test,
                "test 测试 unittest 命令",
            ),
            group(
                "build.toolchains",
                "工具链",
                "配置编译器、调试器与构建工具链。",
                vec![leaf("build.custom-compiler", "自定义编译器")],
            ),
            group(
                "build.cmake",
                "CMake",
                "配置 CMake 生成、构建与缓存选项。",
                vec![leaf("build.cmake.python", "Python 集成")],
            ),
            leaf("build.meson", "Meson"),
            leaf("build.compiledb", "编译数据库"),
            leaf("build.makefile", "Makefile"),
            leaf("build.custom-targets", "自定义构建目标"),
            leaf("build.python-interpreter", "Python 解释器"),
            group(
                "build.docker",
                "Docker",
                "配置 Docker 守护进程、注册表与控制台。",
                vec![
                    leaf("build.docker.registry", "Docker 注册表"),
                    leaf("build.docker.console", "控制台"),
                    leaf("build.docker.compose", "Docker Compose"),
                ],
            ),
            leaf("build.python-console", "Python 控制台"),
            leaf("build.cloud", "云"),
            group(
                "build.dynamic-analysis",
                "动态分析工具",
                "配置 Valgrind、Sanitizers 等动态分析工具。",
                vec![
                    leaf("build.dynamic-analysis.valgrind", "Valgrind"),
                    leaf("build.dynamic-analysis.sanitizers", "Sanitizers"),
                    leaf("build.dynamic-analysis.profiler", "分析器"),
                ],
            ),
            group(
                "build.embedded",
                "嵌入式开发",
                "配置嵌入式工具链与 RTOS 集成。",
                vec![
                    leaf("build.embedded.rtos", "RTOS 集成"),
                    leaf("build.embedded.qnx", "QNX OS"),
                    leaf("build.embedded.stm32", "STM32"),
                    leaf("build.embedded.west", "West"),
                ],
            ),
            group(
                "build.tools",
                "构建工具",
                "配置 Cargo、Make 等外部构建工具。",
                vec![
                    leaf("build.tools.cargo", "Cargo"),
                    leaf("build.tools.make", "Make"),
                ],
            ),
            leaf("build.env-dashboard", "环境仪表板"),
            leaf("build.coverage", "覆盖率"),
            group(
                "build.debugger",
                "调试器",
                "配置 DAP 调试器、调试服务器与调试配置文件。",
                vec![
                    leaf("build.debugger.dap", "DAP 调试器"),
                    leaf("build.debugger.server", "调试服务器"),
                    leaf("build.debugger.profiles", "调试配置文件"),
                    group(
                        "build.debugger.python",
                        "Python 调试器",
                        "配置 Python 调试器、类型呈现器与控制台。",
                        vec![
                            leaf("build.debugger.python.renderers", "Python 类型呈现器"),
                            leaf("build.debugger.python.console", "控制台"),
                        ],
                    ),
                ],
            ),
            leaf("build.run-targets", "运行目标"),
            leaf("build.deploy", "部署"),
        ],
    )
}
