pragma Singleton
import QtQuick
QtObject {
    id:style
    property var preferences:({})
    property var catalog:({families:[],default_family:Qt.platform.os==="windows"?"Segoe UI":Qt.platform.os==="osx"?Qt.application.font.family:"Noto Sans"})
    readonly property var families:catalog.families || []
    /// A theme's own font, used while no interface font is chosen.
    property string themeFamily:""
    readonly property string family:(preferences.ui_font_family || "")===""&&themeFamily!==""?themeFamily:resolve(preferences.ui_font_family || "")
    readonly property int size:preferences.ui_font_size || 12
    readonly property int weight:preferences.ui_font_weight || 400
    readonly property bool italic:preferences.ui_font_italic===true
    readonly property int renderType:preferences.ui_text_rendering==="qt"?Text.QtRendering:Text.NativeRendering
    readonly property int hinting:preferences.ui_text_rendering==="native" || !preferences.ui_text_rendering?Font.PreferFullHinting:Font.PreferDefaultHinting
    readonly property FontMetrics metrics:FontMetrics {font.family:style.family;font.pixelSize:style.size;font.weight:style.weight;font.italic:style.italic;font.hintingPreference:style.hinting}
    readonly property int lineHeight:Math.ceil(metrics.height)
    /// Words for a control that draws them itself: a button, a tab, a menu's or a list's row. Qt takes such
    /// words for markup when they look like it, and ends the program over a picture in them, so a name from
    /// elsewhere must not. It takes "&" for an underlined letter, which LinXTerm has none of.
    function plain(words){
        const said=String(words===undefined || words===null?"":words).replace(/&/g,"&&")
        return said.replace(/</g,"<\u200b").replace(/&lt;/g,"&\u200blt;")
    }
    /// The label beside a control, for a screen reader: the text just before it, or, for a field that
    /// belongs to a check box, that box's words. "" when something else, or nothing, stands there.
    function labelBefore(control,choices){
        const kids=control.parent ? control.parent.children : []
        // A loop, not indexOf: indexOf does not find QML objects in a children list.
        let at=-1;for(let i=0;i<kids.length;i++)if(kids[i]===control)at=i
        for(let i=at-1;i>=0;i--){
            const k=kids[i]
            // Visibility is not read: in a dialog not yet open, everything reads as hidden.
            if(!k)continue
            const words=typeof k.text==="string"?k.text.trim():""
            if(words.length && words.length<=80 && words.indexOf("<")<0 && k.readOnly===undefined && (k.clicked===undefined && k.checked===undefined || choices && k.checked!==undefined))
                return words.replace(/[:：]$/,"")
            return ""
        }
        return ""
    }
    /// The title of the group a control opens, for one with no label of its own; "" when it is not the first there.
    function groupOf(control){
        for(let item=control,n=0;item.parent && n<4;item=item.parent,n++){
            if(typeof item.parent.title==="string")return item.parent.title
            if(item.parent.children[0]!==item)return ""
        }
        return ""
    }
    /// What a row that draws its own texts says to a screen reader: those texts, in order. Buttons in it speak for themselves.
    function textsIn(item){
        if(!item || !item.visible || item.clicked!==undefined)return ""
        if(typeof item.text==="string")return item.text.trim()
        const said=[]
        for(let i=0;i<item.children.length;i++){const one=textsIn(item.children[i]);if(one.length)said.push(one)}
        return said.join(", ")
    }
    function px(original){return Math.max(8,size+original-12)}
    function resolve(requested){return families.find(f=>f.toLowerCase()===requested.toLowerCase()) || catalog.default_family}
    function installed(requested){return !requested.length || families.some(f=>f.toLowerCase()===requested.toLowerCase())}
}
