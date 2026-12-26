pragma Singleton
import QtQuick
QtObject {
    property var preferences: ({})
    property var uiMetrics:null
    readonly property int fontLineHeight:uiMetrics?Math.ceil(uiMetrics.height):0
    readonly property string preset: preferences.control_density || "balanced"
    readonly property int baseHeight:preset === "compact" ? 26 : preset === "roomy" ? 34 : preset === "custom" ? preferences.control_height || 28 : 28
    readonly property int height:Math.max(baseHeight,fontLineHeight+8)
    readonly property int checkSize: preset === "compact" ? 16 : preset === "roomy" ? 20 : preset === "custom" ? preferences.checkbox_size || 18 : 18
    readonly property int padding: preset === "compact" ? 6 : preset === "roomy" ? 12 : preset === "custom" ? preferences.control_padding || 8 : 8
    readonly property int gap: preset === "compact" ? 6 : preset === "roomy" ? 12 : 8
    readonly property int rowHeight: Math.max(26,height)
    readonly property int menuHeight:Math.max(preset==="compact" ? 24 : preset==="roomy" ? 30 : 26,fontLineHeight+6)
    readonly property int toolbarHeight:Math.max(preset==="compact" ? 46 : preset==="roomy" ? 58 : preset==="custom" ? height+24 : 50,fontLineHeight+34)
}
