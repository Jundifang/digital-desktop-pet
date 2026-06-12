import { useEffect } from "react";
import { getCurrentWindow, LogicalPosition, availableMonitors } from "@tauri-apps/api/window";
import { Outlet } from "react-router-dom";
import { PetProvider } from "./context/PetContext";

function App() {
  useEffect(() => {
    const setupWindow = async () => {
      try {
        const appWindow = getCurrentWindow();
        await appWindow.setAlwaysOnTop(true);
        await appWindow.setDecorations(false);
        await appWindow.setSkipTaskbar(true);

        // 获取显示器信息并设置窗口位置在右下角
        const monitors = await availableMonitors();
        if (monitors && monitors.length > 0) {
          // 使用第一个显示器（主显示器）
          const monitor = monitors[0];
          const windowSize = await appWindow.innerSize();
          const x = monitor.size.width - windowSize.width - 50;
          const y = monitor.size.height - windowSize.height - 50;
          
          // 确保坐标不为负数
          const safeX = Math.max(0, x);
          const safeY = Math.max(0, y);
          
          await appWindow.setPosition(new LogicalPosition(safeX, safeY));
          console.log(`窗口位置设置: x=${safeX}, y=${safeY}, 屏幕尺寸: ${monitor.size.width}x${monitor.size.height}`);
        }
      } catch (e) {
        console.log("Window setup (web mode):", e);
      }
    };
    setupWindow();
  }, []);

  return (
    <PetProvider>
      <div className="app-container">
        <nav className="app-nav">
          {/* <Link to="/" className="nav-link">主页</Link>
          <Link to="/settings" className="nav-link">设置</Link> */}
        </nav>
        <Outlet />
      </div>
    </PetProvider>
  );
}

export default App;
