import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Making a theme inside LinXTerm: every part of the theme format, drawn on the whole window while it
// is changed. Saving installs it as an imported theme, which can be exported as a zip to share;
// Cancel puts the look back as it was. Pictures, icons and the font are copied from the files chosen.
UiDialog {
    id:builder
    objectName:"ThemeBuilder"
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    /// The window's actions, and turning a chosen file's address into a path.
    property var act:null
    property var localPath:null
    /// Chooses a saved theme for the window, which then asks whether to keep it.
    property var useTheme:null
    /// The id of the theme the window draws, and drawing it afresh after it was edited and saved
    /// (under its new id, when it was renamed).
    property var themeInUse:null
    property var redrawTheme:null
    parent:Controls.Overlay.overlay;modal:false
    x:parent ? parent.width-width-16 : 0;y:parent ? 60 : 0
    width:Math.min(560,parent ? parent.width-40 : 560);height:Math.min(760,parent ? parent.height-90 : 760)
    title:editingId?"Edit theme":"Make a theme";standardButtons:Dialog.NoButton
    closePolicy:Popup.NoAutoClose
    property var draft:null
    property var files:({})
    property string sourceId:""
    property var before:null
    property var check:({valid:false,problem:"",contrasts:{}})
    property string message:""
    property string savedId:""
    /// An imported theme being edited: saving writes over it. Empty for a new theme or a copy.
    property string editingId:""
    readonly property var areas:[{id:"window",name:"Window"},{id:"home",name:"Home screen"},{id:"sidebar",name:"Sidebar"},{id:"tabs",name:"Tab bar"},{id:"terminal",name:"Terminals"}]
    readonly property var colourNames:[{id:"surface",name:"Surface"},{id:"text",name:"Text"},{id:"accent",name:"Accent"},{id:"attention",name:"Attention"},{id:"danger",name:"Danger"},{id:"success",name:"Success"}]
    /// Background modes: the picture whole, covering, repeated, at its
    /// own size in the middle, or no picture at all.
    readonly property var fitNames:[{id:"fit",name:"Fit"},{id:"fill",name:"Fill"},{id:"tile",name:"Tile"},{id:"centre",name:"Centre"},{id:"none",name:"None"}]
    /// LinXTerm's symbols, which the theme's own icons replace by name.
    property var symbols:[]
    property string iconFilter:""
    readonly property var shownSymbols:symbols.filter(s=>s.indexOf(iconFilter.trim().toLowerCase())>=0)
    readonly property var shapeNames:[{id:"button",name:"Buttons",most:24},{id:"field",name:"Fields",most:24},{id:"menu",name:"Menus",most:24},{id:"dialog",name:"Dialogs",most:24},{id:"tab",name:"Tabs",most:24},{id:"tooltip",name:"Tooltips",most:24},{id:"border",name:"Border width",most:4},{id:"shadow",name:"Shadow depth",most:24}]

    function copy(value){return JSON.parse(JSON.stringify(value))}
    function blank(){
        return {format:"linxterm-theme",version:2,name:"My theme",author:"",based_on:"dark",
            colours:{surface:"#1e2730",text:"#e6edf3",accent:"#7cc4ef",attention:"#e8b86a",danger:"#f08a7a",success:"#86d39b"},
            shape:{button:6,field:6,menu:6,dialog:8,tab:6,tooltip:4,border:1,shadow:6},backgrounds:{}}
    }
    /// Starts from nothing, from a copy of a theme (its icons come along when it has any), or, with
    /// `edit`, from an imported theme itself, which saving then changes.
    function start(fromId,edit){
        message="";savedId="";before=AppStyle.Theme.custom;editingId="";iconFilter=""
        if(symbols.length===0){const s=act("theme_symbols",{});if(s.ok)symbols=s.value.symbols}
        if(fromId){
            const r=act("theme_get",{id:fromId})
            if(!r.ok){message=r.error;return false}
            const theme=r.value.theme
            if(edit===true && !fromId.startsWith("builtin-"))editingId=fromId;else theme.name="Copy of "+theme.name
            draft=theme;files=r.value.files;sourceId=r.value.icons>0?fromId:""
        }else{draft=blank();files={};sourceId=""}
        preview();open();return true
    }
    /// Sets one part of the draft by its path, such as ["shape","button"], and draws it.
    function set(path,value){
        const d=copy(draft);let at=d
        for(let i=0;i<path.length-1;i++){if(at[path[i]]===undefined || at[path[i]]===null)at[path[i]]={};at=at[path[i]]}
        if(value===null || value===undefined || value==="")delete at[path[path.length-1]];else at[path[path.length-1]]=value
        draft=d;redraw.restart()
        // A theme being edited can be saved again after each further change.
        if(editingId){savedId="";message=""}
    }
    function choose(name,path){const f=Object.assign({},files);f[name]=path;files=f;redraw.restart();if(editingId){savedId="";message=""}}
    Timer {id:redraw;interval:120;onTriggered:builder.preview()}
    /// Checks the draft and draws it; a draft that would be hard to read is shown but not saved.
    function preview(){
        const r=act("theme_draft",{theme:draft,files:files})
        if(!r.ok){check={valid:false,problem:r.error,contrasts:{}};return}
        check=r.value
        if(r.value.preview && (r.value.valid || (r.value.problem || "").indexOf("Choose the file")===0))AppStyle.Theme.custom=r.value.preview
    }
    function restore(){AppStyle.Theme.custom=before}
    function save(){
        if(!check.valid){message=check.problem;return false}
        // Icons travel in `files`, the theme's own and those chosen, so one reset here stays reset.
        const r=act("theme_build",{theme:draft,files:files,icons_from:"",replaces:editingId})
        if(!r.ok){message=r.error;return false}
        savedId=r.value.id
        if(!editingId){message="Saved as an imported theme. Choose it in Configuration, or export it to share.";return true}
        // Edited: its files are now its own, and the window takes the change when it draws this theme.
        const was=editingId,used=themeInUse && themeInUse()===was
        editingId=savedId;if(sourceId===was)sourceId=savedId
        const again=act("theme_get",{id:savedId});if(again.ok)files=again.value.files
        if(used && redrawTheme){redrawTheme(savedId);before=AppStyle.Theme.custom}
        message=used?"Saved. The window shows it now.":"Saved."
        return true
    }
    function exportTo(path){
        const r=act("theme_export",{id:savedId,path:path})
        message=r.ok?"Exported to "+r.value.path:r.error
        return r.ok
    }
    function shown(part,area){return draft && draft.backgrounds && draft.backgrounds[area]?draft.backgrounds[area][part]:undefined}
    /// unset (the window's picture, or nothing for the window itself), picture, gradient, or hidden:
    /// None, no picture here even where the window has one.
    function kindOf(area){return shown("gradient",area)?"gradient":shown("image",area)?"picture":shown("fit",area)==="none"?"hidden":"unset"}
    function kindsOf(area){return area==="window"?[{id:"unset",name:"None"},{id:"picture",name:"Picture…"},{id:"gradient",name:"Gradient"}]
        :[{id:"unset",name:"As the window"},{id:"picture",name:"Picture…"},{id:"gradient",name:"Gradient"},{id:"hidden",name:"None"}]}
    function setFit(area,fit){
        if(fit==="none"){setKind(area,"hidden");return}
        const b=copy(draft.backgrounds[area]);b.fit=fit;set(["backgrounds",area],b)
    }
    function setKind(area,kind){
        if(kind==="unset" || (kind==="hidden" && area==="window")){set(["backgrounds",area],null);return}
        if(kind==="hidden"){set(["backgrounds",area],{fit:"none",dim:0});return}
        if(kind==="gradient")set(["backgrounds",area],{gradient:{from:draft.colours.surface || "#203040",to:draft.colours.accent || "#4080a0",horizontal:false},dim:0})
        else pictureChooser.area=area,pictureChooser.open()
    }
    onClosed:restore()
    UiFileDialog {
        id:pictureChooser;property string area:"";title:"Choose a picture";fileMode:NativeDialogs.FileDialog.OpenFile
        nameFilters:["Pictures (*.png *.jpg *.jpeg)"]
        onAccepted:{
            const path=builder.localPath(selectedFile.toString()),ext=path.toLowerCase().endsWith(".png")?".png":".jpg"
            const name=area+ext
            builder.choose(name,path)
            builder.set(["backgrounds",area],{image:name,fit:"fill",dim:area==="terminal"?0.8:0.4})
        }
    }
    /// The theme's own icon for a symbol: the file chosen or carried over, as "icons/<symbol>.svg" or ".png".
    function ownIcon(symbol){return files["icons/"+symbol+".svg"] || files["icons/"+symbol+".png"] || ""}
    function chooseIcon(symbol,path){
        const f=Object.assign({},files);delete f["icons/"+symbol+".svg"];delete f["icons/"+symbol+".png"]
        f["icons/"+symbol+(path.toLowerCase().endsWith(".png")?".png":".svg")]=path
        files=f;redraw.restart();if(editingId){savedId="";message=""}
    }
    function resetIcon(symbol){
        const f=Object.assign({},files);delete f["icons/"+symbol+".svg"];delete f["icons/"+symbol+".png"]
        files=f;redraw.restart();if(editingId){savedId="";message=""}
    }
    readonly property int ownIcons:Object.keys(files).filter(k=>k.indexOf("icons/")===0).length
    UiFileDialog {
        id:iconChooser;property string symbol:"";title:"Choose an icon for "+symbol;fileMode:NativeDialogs.FileDialog.OpenFile
        nameFilters:["Icons (*.svg *.png)"]
        onAccepted:builder.chooseIcon(symbol,builder.localPath(selectedFile.toString()))
    }
    UiFileDialog {
        id:fontChooser;title:"Choose a font";fileMode:NativeDialogs.FileDialog.OpenFile;nameFilters:["Fonts (*.ttf *.otf)"]
        onAccepted:{const path=builder.localPath(selectedFile.toString()),name="font"+(path.toLowerCase().endsWith(".otf")?".otf":".ttf");builder.choose(name,path);builder.set(["font"],name)}
    }
    UiFileDialog {
        id:exportChooser;title:"Export the theme";fileMode:NativeDialogs.FileDialog.SaveFile;nameFilters:["LinXTerm themes (*.zip)"];defaultSuffix:"zip"
        onAccepted:builder.exportTo(builder.localPath(selectedFile.toString()))
    }
    NativeDialogs.ColorDialog {
        id:colourChooser;property var path:[]
        onAccepted:{const c=selectedColor;builder.set(path,"#"+[c.r,c.g,c.b].map(v=>Math.round(v*255).toString(16).padStart(2,"0")).join(""))}
    }
    component HexField: UiTextField {
        property var path:[]
        Layout.preferredWidth:96
        validator:RegularExpressionValidator{regularExpression:/^(#[0-9a-fA-F]{0,6})?$/}
        onEditingFinished:{if(/^#[0-9a-fA-F]{6}$/.test(text) || text==="")builder.set(path,text.toLowerCase())}
    }
    component Swatch: Rectangle {
        property var path:[]
        property string value:""
        width:22;height:22;radius:4;color:value || "transparent";border.color:AppStyle.Theme.edge
        MouseArea {anchors.fill:parent;onClicked:{colourChooser.path=parent.path;if(parent.value)colourChooser.selectedColor=parent.value;colourChooser.open()}}
    }

    contentItem:ColumnLayout {
        spacing:6
        PlainLabel {
            visible:!!builder.draft;Layout.fillWidth:true;wrapMode:Text.WordWrap
            color:builder.check.valid?AppStyle.Theme.color("#8fd18f"):AppStyle.Theme.color("#f08a7a")
            text:builder.check.valid?"Readable. The window shows the theme as you change it.":builder.check.problem || ""
        }
        PlainLabel {visible:builder.message.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#c9b47a");text:builder.message}
        ScrollView {
            id:builderScroll
            Layout.fillWidth:true;Layout.fillHeight:true;clip:true;contentWidth:availableWidth;visible:!!builder.draft
            ColumnLayout {
                width:parent.width;spacing:6
                GridLayout {
                    columns:2;Layout.fillWidth:true
                    PlainLabel {text:"Name"}
                    UiTextField {objectName:"ThemeBuilderName";Layout.fillWidth:true;text:builder.draft?builder.draft.name:"";onEditingFinished:builder.set(["name"],text)}
                    PlainLabel {text:"Author"}
                    UiTextField {Layout.fillWidth:true;text:builder.draft?builder.draft.author || "":"";onEditingFinished:builder.set(["author"],text)}
                    PlainLabel {text:"Based on"}
                    UiComboBox {objectName:"ThemeBuilderBase";model:["Dark","Light"];currentIndex:builder.draft && builder.draft.based_on==="light"?1:0;onActivated:function(i){builder.set(["based_on"],i?"light":"dark")}}
                }
                PlainLabel {text:"Colours";font.bold:true}
                Repeater {
                    model:builder.colourNames
                    RowLayout {
                        required property var modelData
                        PlainLabel {text:modelData.name;Layout.preferredWidth:90}
                        Swatch {path:["colours",modelData.id];value:builder.draft && builder.draft.colours?builder.draft.colours[modelData.id] || "":""}
                        HexField {objectName:"ThemeBuilderColour-"+modelData.id;path:["colours",modelData.id];text:builder.draft && builder.draft.colours?builder.draft.colours[modelData.id] || "":""}
                        PlainLabel {
                            readonly property real ratio:builder.check.contrasts?builder.check.contrasts[modelData.id] || 0:0
                            visible:modelData.id!=="surface" && ratio>0
                            text:ratio.toFixed(1)+":1 on the surface"
                            color:ratio>=(modelData.id==="text"?4.5:3)?AppStyle.Theme.muted:AppStyle.Theme.color("#f08a7a")
                        }
                    }
                }
                RowLayout {
                    PlainLabel {text:"Borders";Layout.preferredWidth:90}
                    Swatch {path:["palette","edge"];value:builder.draft && builder.draft.palette?builder.draft.palette.edge || "":""}
                    HexField {objectName:"ThemeBuilderEdge";path:["palette","edge"];text:builder.draft && builder.draft.palette?builder.draft.palette.edge || "":""}
                    PlainLabel {text:"dialogs, menus, lists and tooltips; empty follows the surface";color:AppStyle.Theme.muted;Layout.fillWidth:true;elide:Text.ElideRight}
                }
                // Borders with colours of their own; empty keeps LinXTerm's colour for each.
                Repeater {
                    model:[{id:"fieldFocus",name:"Typing in",note:"the border of a field being typed in"},{id:"dialogEdge",name:"Dialog frames",note:"the frame round each dialog"},{id:"tabEdge",name:"Chosen tab",note:"the outline of the chosen tab"},{id:"progress",name:"Progress",note:"the fill of progress bars"}]
                    RowLayout {
                        required property var modelData
                        PlainLabel {text:modelData.name;Layout.preferredWidth:90}
                        Swatch {path:["palette",modelData.id];value:builder.draft && builder.draft.palette?builder.draft.palette[modelData.id] || "":""}
                        HexField {objectName:"ThemeBuilderEdge-"+modelData.id;path:["palette",modelData.id];text:builder.draft && builder.draft.palette?builder.draft.palette[modelData.id] || "":""}
                        PlainLabel {text:modelData.note+"; empty keeps LinXTerm's";color:AppStyle.Theme.muted;Layout.fillWidth:true;elide:Text.ElideRight}
                    }
                }
                PlainLabel {text:"Shape";font.bold:true}
                GridLayout {
                    columns:4;Layout.fillWidth:true
                    Repeater {
                        model:builder.shapeNames
                        RowLayout {
                            required property var modelData
                            Layout.columnSpan:2
                            PlainLabel {text:modelData.name;Layout.preferredWidth:90}
                            UiSpinBox {objectName:"ThemeBuilderShape-"+modelData.id;from:0;to:modelData.most;value:builder.draft && builder.draft.shape && builder.draft.shape[modelData.id]!==undefined?builder.draft.shape[modelData.id]:0;onValueModified:builder.set(["shape",modelData.id],value)}
                        }
                    }
                }
                PlainLabel {text:"Glass";font.bold:true}
                GridLayout {
                    columns:3;Layout.fillWidth:true
                    PlainLabel {text:"Menus solid"}
                    Slider {id:menuGlass;from:0.5;to:1;stepSize:0.05;Layout.fillWidth:true;value:builder.draft && builder.draft.glass?builder.draft.glass.menus:1
                        onMoved:builder.set(["glass"],{menus:value,dialogs:dialogGlass.value,blur:blurGlass.value})}
                    PlainLabel {text:Math.round(menuGlass.value*100)+" %"}
                    PlainLabel {text:"Dialogs solid"}
                    Slider {id:dialogGlass;from:0.7;to:1;stepSize:0.05;Layout.fillWidth:true;value:builder.draft && builder.draft.glass?builder.draft.glass.dialogs:1
                        onMoved:builder.set(["glass"],{menus:menuGlass.value,dialogs:value,blur:blurGlass.value})}
                    PlainLabel {text:Math.round(dialogGlass.value*100)+" %"}
                    PlainLabel {text:"Blur"}
                    Slider {id:blurGlass;from:0;to:32;stepSize:1;Layout.fillWidth:true;value:builder.draft && builder.draft.glass?builder.draft.glass.blur:0
                        onMoved:builder.set(["glass"],{menus:menuGlass.value,dialogs:dialogGlass.value,blur:value})}
                    PlainLabel {text:blurGlass.value+" px"}
                }
                PlainLabel {text:"Backgrounds";font.bold:true}
                Repeater {
                    model:builder.areas
                    ColumnLayout {
                        required property var modelData
                        Layout.fillWidth:true
                        RowLayout {
                            PlainLabel {text:modelData.name;Layout.preferredWidth:90}
                            UiComboBox {objectName:"ThemeBuilderBackground-"+modelData.id;readonly property var kinds:builder.kindsOf(modelData.id)
                                model:kinds.map(k=>k.name);currentIndex:Math.max(0,kinds.map(k=>k.id).indexOf(builder.kindOf(modelData.id)))
                                onActivated:function(i){builder.setKind(modelData.id,kinds[i].id)}}
                            UiComboBox {objectName:"ThemeBuilderFit-"+modelData.id;visible:builder.kindOf(modelData.id)==="picture";model:builder.fitNames.map(f=>f.name)
                                currentIndex:Math.max(0,builder.fitNames.map(f=>f.id).indexOf(builder.shown("fit",modelData.id) || "fill"))
                                onActivated:function(i){builder.setFit(modelData.id,builder.fitNames[i].id)}}
                            PlainLabel {visible:builder.kindOf(modelData.id)==="hidden";text:"no picture here";color:AppStyle.Theme.muted}
                        }
                        RowLayout {
                            visible:builder.kindOf(modelData.id)==="gradient"
                            PlainLabel {text:"From";Layout.leftMargin:94}
                            HexField {path:["backgrounds",modelData.id,"gradient","from"];text:builder.shown("gradient",modelData.id)?builder.shown("gradient",modelData.id).from:""}
                            PlainLabel {text:"to"}
                            HexField {path:["backgrounds",modelData.id,"gradient","to"];text:builder.shown("gradient",modelData.id)?builder.shown("gradient",modelData.id).to:""}
                            UiCheckBox {text:"Across";checked:!!builder.shown("gradient",modelData.id) && builder.shown("gradient",modelData.id).horizontal;onToggled:builder.set(["backgrounds",modelData.id,"gradient","horizontal"],checked)}
                        }
                        RowLayout {
                            visible:builder.kindOf(modelData.id)==="picture" || builder.kindOf(modelData.id)==="gradient"
                            PlainLabel {text:"Dim";Layout.leftMargin:94}
                            Slider {from:0;to:0.9;stepSize:0.05;Layout.fillWidth:true;value:builder.shown("dim",modelData.id) || 0;onMoved:builder.set(["backgrounds",modelData.id,"dim"],value)}
                        }
                    }
                }
                PlainLabel {text:"Font and terminal";font.bold:true}
                RowLayout {
                    PlainLabel {text:"Font";Layout.preferredWidth:90}
                    PlainLabel {text:builder.draft && builder.draft.font?"From the file chosen":"The interface's own";Layout.fillWidth:true}
                    IconButton {symbol:"folder";text:"Choose…";onClicked:fontChooser.open()}
                    IconButton {symbol:"delete";text:"Clear";enabled:!!builder.draft && !!builder.draft.font;onClicked:builder.set(["font"],null)}
                }
                Repeater {
                    model:[{id:"background",name:"Terminal background"},{id:"foreground",name:"Terminal text"},{id:"cursor",name:"Cursor"}]
                    RowLayout {
                        required property var modelData
                        PlainLabel {text:modelData.name;Layout.preferredWidth:130}
                        Swatch {path:["terminal",modelData.id];value:builder.draft && builder.draft.terminal?builder.draft.terminal[modelData.id] || "":""}
                        HexField {path:["terminal",modelData.id];text:builder.draft && builder.draft.terminal?builder.draft.terminal[modelData.id] || "":""}
                        PlainLabel {text:"empty keeps the scheme's";color:AppStyle.Theme.muted}
                    }
                }
                PlainLabel {id:iconsHeading;text:"Icons";font.bold:true}
                PlainLabel {
                    Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.muted
                    text:"Replace any of LinXTerm's icons with an SVG or PNG of your own (at most 256 KB; an SVG must stand alone). "+(builder.ownIcons===1?"1 icon is the theme's own.":builder.ownIcons+" icons are the theme's own.")
                }
                UiTextField {objectName:"ThemeBuilderIconFilter";Layout.fillWidth:true;placeholderText:"Find an icon by name";text:builder.iconFilter;onTextEdited:builder.iconFilter=text}
                GridLayout {
                    columns:2;Layout.fillWidth:true;columnSpacing:12;rowSpacing:2
                    Repeater {
                        model:builder.shownSymbols
                        RowLayout {
                            required property string modelData
                            Layout.fillWidth:true;spacing:4
                            readonly property bool own:builder.ownIcon(modelData)!==""
                            Image {source:AppStyle.Theme.icon(modelData);sourceSize:Qt.size(18,18);Layout.preferredWidth:18;Layout.preferredHeight:18;fillMode:Image.PreserveAspectFit}
                            PlainLabel {text:modelData;Layout.fillWidth:true;elide:Text.ElideRight;font.bold:parent.own}
                            UiButton {objectName:"ThemeBuilderIcon-"+modelData;text:"Choose…";onClicked:{iconChooser.symbol=modelData;iconChooser.open()}}
                            UiButton {text:"Reset";enabled:parent.own;onClicked:builder.resetIcon(modelData)}
                        }
                    }
                }
            }
        }
        RowLayout {
            Layout.alignment:Qt.AlignRight
            IconButton {objectName:"ThemeBuilderSave";symbol:"save";text:"Save theme";enabled:builder.check.valid && !builder.savedId;onClicked:builder.save()}
            IconButton {objectName:"ThemeBuilderExport";symbol:"export";text:"Export…";enabled:builder.savedId.length>0;onClicked:exportChooser.open()}
            IconButton {objectName:"ThemeBuilderUse";symbol:"accept";text:"Use it";enabled:builder.savedId.length>0;onClicked:{const id=builder.savedId;builder.close();builder.useTheme(id)}}
            IconButton {symbol:"cancel";text:builder.savedId?"Close":"Cancel";onClicked:builder.close()}
        }
    }
}
