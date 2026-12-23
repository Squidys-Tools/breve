// Run by KWin once, to carry out ORDER (`model::arrange::kwin::Order`).
(function (order) {
    const window = workspace.stackingOrder.find((window) => window.internalId.toString().startsWith(order.id));
    if (!window || !window.moveable) {
        return;
    }
    // KWin's own tiles would take the window back.
    if (window.tile) {
        window.tile.unmanage(window);
    }
    // A window maximizes on the screen it is on.
    if (!order.maximize || window.output.name !== order.screen) {
        window.setMaximize(false, false);
        window.frameGeometry = order.frame;
    }
    if (order.maximize) {
        window.setMaximize(true, true);
    }
})(ORDER);
