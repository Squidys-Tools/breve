// Run by KWin for as long as the kit is on. ADDRESS is breve's on the session bus.
registerShortcut("breve-arrange", "Breve: Arrange windows (hold)", "CapsLock", function () {
    const window = workspace.activeWindow;
    // Panels, the desktop, fullscreen apps and breve's own surfaces can't be moved.
    if (!window || !window.moveable || !(window.normalWindow || window.dialog || window.utility)) {
        return;
    }
    const plain = (area) => ({ x: area.x, y: area.y, width: area.width, height: area.height });
    const told = {
        pointer: { x: workspace.cursorPos.x, y: workspace.cursorPos.y },
        window: {
            id: window.internalId.toString(),
            app: window.desktopFileName || window.resourceClass,
            screen: window.output.name,
            frame: plain(window.frameGeometry),
            maximized: window.maximizeMode === 3,
            resizable: window.resizeable,
        },
        screens: workspace.screens.map((screen) => ({
            name: screen.name,
            scale: screen.devicePixelRatio,
            area: plain(screen.geometry),
            work: plain(workspace.clientArea(KWin.MaximizeArea, screen, workspace.currentDesktop)),
        })),
    };
    callDBus("ADDRESS", "/arrange", "breve.Arrange", "Held", JSON.stringify(told));
});
