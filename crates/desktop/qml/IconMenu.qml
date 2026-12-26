import QtQuick
import QtQuick.Controls.Basic
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A LinXTerm menu: compact icon rows, in a frame that takes the theme's corners, border, shadow
// and glass.
Menu {
    id:menu
    delegate: Component { IconMenuItem { } }
    background: Rectangle {
        implicitWidth:200; implicitHeight:AppStyle.Density.rowHeight
        color:AppStyle.Theme.seeThrough(menu.palette.window, AppStyle.Theme.menuOpacity)
        border.color:menu.palette.dark; border.width:AppStyle.Theme.borderWidth
        radius:AppStyle.Theme.radius("menu",0)
        ThemeShadow { radius:parent.radius }
        ThemeGlass { radius:parent.radius; visible:AppStyle.Theme.menuOpacity < 1 }
    }
}
