import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A session folder's terminal settings. Each setting is set here or left to the
// folder above, and from the top to Configuration. Sessions in the folder and its subfolders use
// them for whatever they do not set themselves; those that do can be handed back to the folder.
UiDialog {
    id:dialog
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    objectName:"FolderTerminalDialog"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(560,parent ? parent.width-40 : 560)
    title:"Terminal settings for "+folderName
    standardButtons:Dialog.NoButton
    signal save(var terminal,bool follow)
    property string folder:""
    property var data:({})
    property var schemes:[]
    property var macros:[]
    property var highlightSets:[]
    property int globalFontSize:14
    property var chosenSets:[]
    property string problem:""
    readonly property string folderName:folder.length>80?"…"+folder.substring(folder.length-79):folder
    readonly property var above:data.above || ({})
    readonly property var sessions:data.sessions || []
    function schemeName(id){const s=schemes.find(x=>x.id===id);return s?s.name:id}
    function macroName(id){const m=macros.find(x=>x.id===id);return m?m.name:id}
    function setName(id){const s=highlightSets.find(x=>x.id===id);return s?s.name:id}
    // What the folder would have without its own value, in words.
    function from(source,show,otherwise){return source?"From "+source[0]+": "+show(source[1]):otherwise}
    function edit(path,value){
        folder=path;data=value;problem=""
        const own=value.own || {}
        setFont.checked=own.font_size!==undefined && own.font_size!==null
        fontSize.value=setFont.checked?own.font_size:(above.font_size?above.font_size[1]:globalFontSize)
        setScheme.checked=!!own.color_scheme
        scheme.currentIndex=Math.max(0,schemes.findIndex(s=>s.id===(own.color_scheme || (above.color_scheme?above.color_scheme[1]:""))))
        setSets.checked=!!own.highlight_sets
        chosenSets=(own.highlight_sets || (above.highlight_sets?above.highlight_sets[1]:highlightSets.filter(s=>s.on).map(s=>s.id))).slice()
        setMacro.checked=!!own.startup_macro
        startMacro.currentIndex=Math.max(0,macros.findIndex(m=>m.id===own.startup_macro))
        follow.checked=false
        open()
    }
    function chosen(){
        const t={}
        if(setFont.checked)t.font_size=fontSize.value
        if(setScheme.checked && schemes[scheme.currentIndex])t.color_scheme=schemes[scheme.currentIndex].id
        if(setSets.checked)t.highlight_sets=chosenSets.filter(id=>highlightSets.some(s=>s.id===id))
        if(setMacro.checked && macros[startMacro.currentIndex])t.startup_macro=macros[startMacro.currentIndex].id
        return t
    }
    // Sessions here that set one of the settings this folder sets, and so do not follow it.
    function ownCount(){
        const t=chosen()
        return sessions.filter(s=>{const own=s.terminal || {};return (t.font_size!==undefined && own.inherit_font_size!==true) || (t.color_scheme && !!own.color_scheme) || (t.highlight_sets && !!own.highlight_sets) || (t.startup_macro && !!own.startup_macro)}).length
    }
    property int ownSessions:0
    function recount(){ownSessions=ownCount()}
    onOpened:recount()
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        UiLabel {text:"Sessions in this folder and the folders inside it use these, unless they set their own.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true}
        // Every cell stays in the grid: a hidden one would move the cells after it.
        GridLayout {
            columns:3;columnSpacing:12;rowSpacing:AppStyle.Density.gap;Layout.fillWidth:true
            UiCheckBox {id:setFont;objectName:"FolderSetFont";text:"Font size";onToggled:dialog.recount()}
            RowLayout {enabled:setFont.checked;UiSpinBox {id:fontSize;objectName:"FolderFontSize";from:9;to:28;value:14} PlainLabel {text:"pixels";color:AppStyle.Theme.muted}}
            PlainLabel {text:setFont.checked?"":dialog.from(dialog.above.font_size,v=>v+" px","From Configuration: "+dialog.globalFontSize+" px");color:AppStyle.Theme.muted;elide:Text.ElideMiddle;Layout.fillWidth:true}
            UiCheckBox {id:setScheme;objectName:"FolderSetScheme";text:"Colours";onToggled:dialog.recount()}
            UiComboBox {id:scheme;objectName:"FolderScheme";enabled:setScheme.checked;Layout.preferredWidth:200;model:dialog.schemes.map(s=>s.name)}
            PlainLabel {text:setScheme.checked?"":dialog.from(dialog.above.color_scheme,v=>dialog.schemeName(v),"From Settings");color:AppStyle.Theme.muted;elide:Text.ElideMiddle;Layout.fillWidth:true}
            UiCheckBox {id:setSets;objectName:"FolderSetHighlight";text:"Highlighting";onToggled:dialog.recount()}
            Item {implicitWidth:1;implicitHeight:1}
            PlainLabel {text:setSets.checked?"":dialog.from(dialog.above.highlight_sets,v=>v.map(id=>dialog.setName(id)).join(", ") || "none","From Settings");color:AppStyle.Theme.muted;elide:Text.ElideRight;Layout.fillWidth:true}
        }
        Flow {
            visible:setSets.checked;Layout.fillWidth:true;Layout.leftMargin:24;spacing:8
            Repeater {
                model:dialog.highlightSets
                UiCheckBox {required property var modelData;text:modelData.name;checked:dialog.chosenSets.indexOf(modelData.id)>=0;onToggled:dialog.chosenSets=checked?dialog.chosenSets.filter(x=>x!==modelData.id).concat([modelData.id]):dialog.chosenSets.filter(x=>x!==modelData.id)}
            }
        }
        RowLayout {
            Layout.fillWidth:true;spacing:12
            UiCheckBox {id:setMacro;objectName:"FolderSetMacro";text:"Run a macro after connecting";enabled:dialog.macros.length>0;onToggled:dialog.recount()}
            UiComboBox {id:startMacro;objectName:"FolderMacro";enabled:setMacro.checked;Layout.preferredWidth:200;model:dialog.macros.map(m=>m.name)}
            PlainLabel {visible:!setMacro.checked;text:dialog.from(dialog.above.startup_macro,v=>dialog.macroName(v),"");color:AppStyle.Theme.muted;elide:Text.ElideMiddle;Layout.fillWidth:true}
        }
        UiLabel {
            text:dialog.sessions.length===0?"No terminal sessions are in this folder yet; new ones follow it."
                :dialog.ownSessions===0?(dialog.sessions.length===1?"The 1 terminal session here follows it.":"All "+dialog.sessions.length+" terminal sessions here follow it.")
                :(dialog.ownSessions===1?"1":dialog.ownSessions)+" of the "+dialog.sessions.length+" terminal sessions here "+(dialog.ownSessions===1?"sets":"set")+" some of these themselves."
            textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.muted
        }
        UiCheckBox {id:follow;objectName:"FolderFollow";visible:dialog.ownSessions>0;text:"Make them follow this folder instead (Undo is in the folder's menu)"}
        UiLabel {text:dialog.problem;visible:text.length>0;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b")}
        RowLayout {Layout.alignment:Qt.AlignHCenter
            IconButton {objectName:"FolderTerminalSave";symbol:"accept";text:"Save";onClicked:dialog.save(dialog.chosen(),follow.visible && follow.checked)}
            IconButton {symbol:"cancel";text:"Cancel";onClicked:dialog.close()}
        }
    }
}
