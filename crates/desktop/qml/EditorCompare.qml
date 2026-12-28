import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The editor's text beside another one: what it was when opened or last saved, so that
// changes can be looked over before saving, the file as it is on the server now, or another file from a
// file panel, an editor tab or this computer. The editor's own text is always on the right, and a
// difference can be put into it from the left. The core finds the differences.
Rectangle {
    id:view
    required property var editor
    readonly property var manager:editor.manager
    /// "saved" for the changes since the last save, otherwise "file"; empty while nothing is shown.
    property string kind:""
    property string leftName:""
    property string leftText:""
    property string rightText:""
    property var leftLines:[]
    property var rightLines:[]
    property var blocks:[]
    property var rows:[]
    /// Stretches of unchanged lines a person opened, by their first line on the left.
    property var opened:({})
    property int at:-1
    /// What differs besides the text, such as the line endings.
    property string beside:""
    property string problem:""
    readonly property bool reading:reader.wanted.length>0 || waiting!==null
    property var waiting:null
    readonly property int unchangedShown:3
    readonly property int rowHeight:Math.ceil(metrics.height)+3
    readonly property int numberWidth:Math.ceil(metrics.advanceWidth("0".repeat(Math.max(3,String(Math.max(leftLines.length,rightLines.length)).length))))+14
    readonly property int middle:Math.max(26,AppStyle.Density.height)
    property real across:0
    property real widest:0
    readonly property string summary:problem.length?problem:reading?"Reading the file…":!blocks.length?(kind==="saved"?"Nothing has changed.":"The two are the same."):blocks.length+(blocks.length===1?" difference":" differences")+(at>=0?", number "+(at+1)+" shown":"")
    visible:kind.length>0;color:AppStyle.Theme.color("#151515")
    Accessible.role:Accessible.Pane;Accessible.name:"Comparison"

    // ---- What is compared
    /// The text as it was opened or last saved, against the text now.
    function showSaved(){
        begin("saved",editor.wasSaved?"As last saved":"As opened")
        const also=[]
        if(editor.mixedEndings)also.push("Saving also writes "+editor.endingName()+" line endings throughout.")
        if(editor.encoding!==editor.readEncoding)also.push("Saving also changes the encoding from "+editor.encodingName(editor.readEncoding)+" to "+editor.encodingName(editor.encoding)+".")
        found({text:editor.unchangedText},also.join(" "))
    }
    function showServer(){showRemote(editor.target,editor.path,"The file as it is now"+(editor.source.length?" ("+editor.safe(editor.source)+")":""))}
    function showRemote(target,path,name){
        const from=editor.host && editor.host.hub?editor.host.hub.sourceName(target):""
        begin("file",name || editor.asWritten(path)+(from.length?" ("+editor.safe(from)+")":""))
        reader.read(target,path)
    }
    function showLocal(path){
        begin("file",editor.safe(path)+" (This computer)")
        const r=call("editor_open_local",{path:path})
        if(r.ok)found({text:r.value.text,line_ending:r.value.line_ending,bom:r.value.bom,encoding:r.value.encoding});else failed(r.error)
    }
    /// Another editor tab, with what was typed in it.
    function showDocument(other){
        begin("file",other.shownPath+(other.source.length?" ("+other.safe(other.source)+")":"")+(other.dirty?", as typed":""))
        found({text:other.content,line_ending:other.lineEnding,bom:other.bom,encoding:other.encoding})
    }
    function begin(what,name){
        reader.stop();waiting=null
        kind=what;leftName=name;beside="";problem="";leftText="";blocks=[];rows=[];opened={};at=-1;across=0
        leftLines=[];rightLines=[];list.forceActiveFocus()
    }
    function takeFocus(){list.forceActiveFocus()}
    function failed(text){problem="Not compared: "+text}
    /// The other text is here. A file of its own may differ in how it is stored as well.
    function found(other,also){
        // Only a file still being opened: its own text comes first.
        if(!editor.loaded){waiting={other:other,also:also};if(editor.failed)failed(editor.message);return}
        waiting=null;leftText=other.text
        const more=[]
        if(other.line_ending && other.text.indexOf("\n")>=0 && editor.content.indexOf("\n")>=0 && other.line_ending!==editor.lineEnding)more.push("Line endings: "+(other.line_ending==="crlf"?"CRLF":"LF")+" on the left, "+editor.endingName()+" on the right.")
        if(other.encoding && (other.encoding!==editor.encoding || other.bom!==editor.bom))more.push("Encoding: "+editor.encodingName(other.encoding)+(other.bom?" with a byte order mark":"")+" on the left, "+editor.encodingName(editor.encoding)+(editor.bom?" with a byte order mark":"")+" on the right.")
        beside=also || more.join(" ")
        compare(0)
    }
    Connections {target:view.editor
        function onLoadedChanged(){if(view.waiting && view.editor.loaded)Qt.callLater(function(){if(view.waiting)view.found(view.waiting.other,view.waiting.also)})}
        function onFailedChanged(){if(view.waiting && view.editor.failed)view.failed(view.editor.message)}
        // Saved, or put back as it was: there is nothing left to look over.
        function onDirtyChanged(){if(view.kind==="saved" && !view.editor.dirty)view.close()}
    }
    function call(name,payload){return JSON.parse(manager.action(name,JSON.stringify(payload)))}
    /// Finds the differences again and goes to the one with this number, or the last there is.
    function compare(place){
        rightText=editor.content
        const r=call("editor_compare",{left:leftText,right:rightText,ignore_space:spaces.checked})
        if(!r.ok){failed(r.error);return}
        problem="";leftLines=leftText.split("\n");rightLines=rightText.split("\n");blocks=r.value
        let longest="";for(const lines of [leftLines,rightLines])for(const line of lines)if(line.length>longest.length)longest=line
        widest=metrics.advanceWidth(shown(longest,[]).map(p=>p.text).join(""))+20
        across=Math.min(across,mostAcross());layOut();at=-1
        if(blocks.length)go(Math.max(0,Math.min(place,blocks.length-1)))
    }
    function close(){if(!kind.length)return;reader.stop();waiting=null;kind="";leftText="";rightText="";leftLines=[];rightLines=[];blocks=[];rows=[];editor.focusText()}

    // ---- The rows shown: the differences, and the lines between them, or as many as a person wants
    function layOut(){
        const out=[],few=onlyChanges.checked
        let left=0,right=0
        const between=function(count,first,last){
            const head=first?0:unchangedShown,tail=last?0:unchangedShown,hidden=count-head-tail
            const fold=few && hidden>1 && !opened[left]
            for(let n=0;n<count;n++){
                if(fold && n===head){out.push({kind:"fold",left:left,count:hidden});n+=hidden-1;continue}
                out.push({kind:"same",left:left+n,right:right+n})
            }
            left+=count;right+=count
        }
        blocks.forEach(function(block,index){
            between(block.left-left,index===0,false)
            block.pairs.forEach((pair,n)=>out.push({kind:"pair",block:index,first:n===0,left:pair.left,right:pair.right,leftChanged:pair.left_changed,rightChanged:pair.right_changed}))
            left+=block.left_count;right+=block.right_count
        })
        between(leftLines.length-left,!blocks.length,true)
        rows=out
    }
    function open(left){opened[left]=true;const kept=list.contentY;layOut();list.contentY=kept}
    function rowOf(index){return rows.findIndex(r=>r.kind==="pair" && r.block===index && r.first)}
    function go(index){
        if(index<0 || index>=blocks.length)return false
        at=index
        const row=rowOf(index);if(row<0)return false
        const wanted=row*rowHeight,room=list.height,length=blocks[index].pairs.length*rowHeight
        if(wanted<list.contentY || wanted+Math.min(length,room)>list.contentY+room)scrollTo(wanted-Math.min(room/3,4*rowHeight))
        return true
    }
    function next(back){return go(at<0?0:back?at-1:at+1)}
    function scrollTo(y){list.contentY=Math.max(0,Math.min(y,Math.max(0,rows.length*rowHeight-list.height)))}
    function mostAcross(){return Math.max(0,widest-(width-middle)/2+numberWidth)}
    function scrollAcross(by){across=Math.max(0,Math.min(across+by,mostAcross()))}

    /// Puts the left side of a difference into the editor's text, as one step that can be undone.
    function take(index){
        const block=blocks[index]
        if(!block || editor.busy || editor.protectedText || !editor.loaded)return false
        if(editor.content!==rightText){compare(index);return false}
        const lines=leftLines.slice(block.left,block.left+block.left_count)
        let from=0;for(let n=0;n<block.right;n++)from+=rightLines[n].length+1
        let to=from;for(let n=0;n<block.right_count;n++)to+=rightLines[block.right+n].length+1
        let text=lines.map(l=>l+"\n").join("")
        // The last line has no line break of its own, so the one before it goes, or comes, instead.
        if(to>rightText.length){
            to=rightText.length;text=text.slice(0,-1)
            if(from>to){from=to;if(lines.length)text="\n"+text}else if(!lines.length && from>0)from--
        }
        editor.replaceText(from,to,text)
        if(kind.length)compare(index)
        return true
    }

    /// A line as it is drawn: tabs to their columns, and the parts that changed apart.
    function shown(line,changed){
        const parts=[],most=4000,edges=[]
        let from=0
        for(const c of changed || []){if(c[0]>from)edges.push([from,c[0],false]);edges.push([c[0],c[1],true]);from=c[1]}
        if(from<line.length || !edges.length)edges.push([from,line.length,false])
        let column=0
        for(const e of edges){
            let text=""
            for(const c of line.slice(e[0],Math.min(e[1],most))){
                if(c==="\t"){const n=editor.tabColumns-column%editor.tabColumns;text+=" ".repeat(n);column+=n}
                else{text+=c<" " || c==="\u007f"?"\u00b7":c;column++}
            }
            if(e[1]>most)text+=" …"
            parts.push({text:text,changed:e[2]})
            if(e[1]>most)break
        }
        return parts
    }

    // The other file, read on its own connection, which its file panel keeps using meanwhile.
    Item {
        id:reader
        property string wanted:""
        property string path:""
        property int job:0
        property int tries:0
        function act(command,payload){return JSON.parse(view.manager.sftp_action(command,JSON.stringify(Object.assign({id:wanted},payload)),""))}
        function read(target,file){wanted=target;path=file;job=0;tries=0;submit()}
        function stop(){wanted="";job=0;again.stop()}
        function submit(){
            const r=act("submit",{operation:{op:"read_text",path:path}})
            if(r.ok){job=r.job_id;return}
            if(String(r.error).startsWith("Wait for the current") && ++tries<120){again.restart();return}
            stop();view.failed(r.error)
        }
        function poll(){
            const status=act("status",{})
            if(!status.ok || ["not_connected","disconnected","error"].includes(status.phase)){stop();view.failed("The file connection ended.");return}
            const result=(status.recent_edits || []).find(e=>e.job_id===job) || status.last_edit
            if(!result || result.job_id!==job || ["running","waiting"].includes(result.state))return
            if(result.state!=="complete"){stop();view.failed(result.message);return}
            const text=act("read_text",{job:job});act("release_text",{job:job});stop()
            if(text.ok)view.found(text);else view.failed(text.error)
        }
        Timer {interval:80;repeat:true;running:reader.job>0;onTriggered:reader.poll()}
        Timer {id:again;interval:250;onTriggered:reader.submit()}
    }
    FontMetrics {id:metrics;font.family:Qt.platform.os==="windows"?"Consolas":"DejaVu Sans Mono";font.pixelSize:AppStyle.Typography.px(13)}
    Shortcut {enabled:view.visible && view.editor.current;sequence:"F7";onActivated:view.next(false)}
    Shortcut {enabled:view.visible && view.editor.current;sequence:"Shift+F7";onActivated:view.next(true)}
    Shortcut {enabled:view.visible && view.editor.current;sequence:"Escape";onActivated:view.close()}
    // Clicks and the wheel stay here: the editor's text is behind.
    MouseArea {anchors.fill:parent;acceptedButtons:Qt.AllButtons;hoverEnabled:true;onWheel:function(wheel){wheel.accepted=true}}

    component Side:Item {
        id:side
        property var number:null
        property string line:""
        property var changed:[]
        property color tint:"transparent"
        property color strong:"transparent"
        height:view.rowHeight;clip:true
        Rectangle {anchors.fill:parent;color:side.number===null?AppStyle.Theme.color("#1c1c1c"):side.tint}
        Item {
            x:view.numberWidth;width:parent.width-x;height:parent.height;clip:true
            Row {
                x:4-view.across
                Repeater {model:side.number===null?[]:view.shown(side.line,side.changed)
                    Rectangle {
                        required property var modelData
                        width:words.implicitWidth;height:view.rowHeight;color:modelData.changed?side.strong:"transparent"
                        Text {id:words;text:parent.modelData.text;textFormat:Text.PlainText;font:metrics.font;color:AppStyle.Theme.color("#dedede");anchors.verticalCenter:parent.verticalCenter}
                    }
                }
            }
        }
        Text {width:view.numberWidth-8;height:parent.height;horizontalAlignment:Text.AlignRight;verticalAlignment:Text.AlignVCenter;text:side.number===null?"":side.number+1;textFormat:Text.PlainText;font:metrics.font;color:AppStyle.Theme.color("#8a8a8a")}
    }

    ColumnLayout {
        anchors.fill:parent;spacing:0
        Flow {
            Layout.fillWidth:true;Layout.margins:4;spacing:4
            IconButton {objectName:"CompareClose";symbol:"close";text:"Close";onClicked:view.close();ToolTip.visible:hovered;ToolTip.delay:600;ToolTip.text:"Close the comparison (Esc)"}
            IconButton {objectName:"CompareSave";visible:view.kind==="saved";symbol:"save";text:"Save";enabled:view.editor.dirty && !view.editor.busy;onClicked:view.editor.save(false)}
            IconButton {objectName:"ComparePrevious";symbol:"back";text:"Previous";enabled:view.at>0;onClicked:view.next(true);ToolTip.visible:hovered;ToolTip.delay:600;ToolTip.text:"The difference before this one (Shift+F7)"}
            IconButton {objectName:"CompareNext";symbol:"forward";text:"Next";enabled:view.at<view.blocks.length-1;onClicked:view.next(false);ToolTip.visible:hovered;ToolTip.delay:600;ToolTip.text:"The difference after this one (F7)"}
            UiCheckBox {id:onlyChanges;objectName:"CompareOnlyChanges";text:"Only the differences";checked:true;onToggled:{view.layOut();if(view.at>=0)view.go(view.at)}}
            UiCheckBox {id:spaces;objectName:"CompareSpaces";text:"Ignore spaces";onToggled:view.compare(0)}
            UiLabel {objectName:"CompareSummary";height:AppStyle.Density.height;verticalAlignment:Text.AlignVCenter;text:view.summary;textFormat:Text.PlainText;color:view.problem.length?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#dedede")}
        }
        UiLabel {objectName:"CompareBeside";visible:text.length>0;Layout.fillWidth:true;Layout.leftMargin:8;Layout.rightMargin:8;Layout.bottomMargin:4;wrapMode:Text.WordWrap;text:view.beside;textFormat:Text.PlainText;color:AppStyle.Theme.color("#e4b16b")}
        Rectangle {
            Layout.fillWidth:true;implicitHeight:Math.max(leftTitle.implicitHeight,rightTitle.implicitHeight)+8;color:AppStyle.Theme.color("#222222")
            readonly property real half:(width-view.middle)/2
            UiLabel {id:leftTitle;objectName:"CompareLeftName";x:8;width:parent.half-12;anchors.verticalCenter:parent.verticalCenter;elide:Text.ElideMiddle;text:view.leftName;textFormat:Text.PlainText;font.bold:true}
            UiLabel {id:rightTitle;objectName:"CompareRightName";x:parent.half+view.middle+8;width:parent.half-12;anchors.verticalCenter:parent.verticalCenter;elide:Text.ElideMiddle;text:(view.kind==="saved"?"Your text now: ":"In the editor: ")+view.editor.safe(view.editor.fileName);textFormat:Text.PlainText;font.bold:true}
        }
        ListView {
            id:list;objectName:"CompareRows"
            Layout.fillWidth:true;Layout.fillHeight:true;clip:true;boundsBehavior:Flickable.StopAtBounds;model:view.rows.length;reuseItems:false;activeFocusOnTab:true
            Accessible.role:Accessible.List;Accessible.name:view.summary
            ScrollBar.vertical:ScrollBar {policy:ScrollBar.AsNeeded}
            Keys.onPressed:function(event){
                const page=height-2*view.rowHeight
                const by={[Qt.Key_Up]:-view.rowHeight,[Qt.Key_Down]:view.rowHeight,[Qt.Key_PageUp]:-page,[Qt.Key_PageDown]:page}[event.key]
                if(by!==undefined)view.scrollTo(contentY+by)
                else if(event.key===Qt.Key_Home)view.scrollTo(0)
                else if(event.key===Qt.Key_End)view.scrollTo(view.rows.length*view.rowHeight)
                else if(event.key===Qt.Key_Left)view.scrollAcross(-60)
                else if(event.key===Qt.Key_Right)view.scrollAcross(60)
                else return
                event.accepted=true
            }
            WheelHandler {acceptedModifiers:Qt.ShiftModifier;onWheel:function(event){view.scrollAcross(-(event.angleDelta.x || event.angleDelta.y)/2)}}
            WheelHandler {acceptedModifiers:Qt.NoModifier;orientation:Qt.Horizontal;onWheel:function(event){view.scrollAcross(-event.angleDelta.x/2)}}
            delegate:Item {
                id:row
                required property int index
                readonly property var entry:view.rows[index] || ({kind:"same",left:null,right:null})
                readonly property real half:(width-view.middle)/2
                readonly property bool differs:entry.kind==="pair"
                readonly property bool here:differs && entry.block===view.at
                readonly property string leftLine:entry.kind==="fold" || entry.left===null?"":view.leftLines[entry.left] || ""
                readonly property string rightLine:entry.kind==="fold" || entry.right===null || entry.right===undefined?"":view.rightLines[entry.right] || ""
                width:ListView.view?ListView.view.width:0;height:view.rowHeight
                Accessible.role:Accessible.ListItem
                Accessible.name:entry.kind==="fold"?entry.count+" lines the same":!differs?"Line "+(entry.right+1)+": "+rightLine:entry.left===null?"Added, line "+(entry.right+1)+": "+rightLine:entry.right===null?"Removed, line "+(entry.left+1)+": "+leftLine:"Changed, line "+(entry.right+1)+": "+rightLine+", was: "+leftLine
                Side {
                    visible:row.entry.kind!=="fold";width:row.half;number:row.entry.kind==="fold"?null:row.entry.left;line:row.leftLine;changed:row.entry.leftChanged || []
                    tint:row.differs?AppStyle.Theme.color("#3a2222"):"transparent";strong:AppStyle.Theme.color("#7a3030")
                }
                Side {
                    visible:row.entry.kind!=="fold";x:row.half+view.middle;width:row.half;number:row.entry.kind==="fold" || row.entry.right===undefined?null:row.entry.right;line:row.rightLine;changed:row.entry.rightChanged || []
                    tint:row.differs?AppStyle.Theme.color("#1f3524"):"transparent";strong:AppStyle.Theme.color("#2c6438")
                }
                Rectangle {
                    x:row.half;width:view.middle;height:parent.height;color:row.here?AppStyle.Theme.color("#333a40"):AppStyle.Theme.color("#1c1c1c")
                    Rectangle {visible:row.here;width:2;height:parent.height;color:AppStyle.Theme.color("#6fb3e8")}
                }
                UiToolButton {
                    objectName:"CompareTake";visible:row.differs && row.entry.first===true;x:row.half;width:view.middle;height:parent.height;padding:0;text:"\u2192"
                    enabled:!view.editor.protectedText && !view.editor.busy;onClicked:view.take(row.entry.block)
                    Accessible.name:tip;readonly property string tip:view.kind==="saved"?"Put this back as it was":"Put the left side of this difference into your text"
                    ToolTip.visible:hovered;ToolTip.delay:500;ToolTip.text:tip+" (undo takes it back)"
                }
                Rectangle {
                    visible:row.entry.kind==="fold";anchors.fill:parent;color:foldArea.containsMouse?AppStyle.Theme.color("#2c3338"):AppStyle.Theme.color("#20262a")
                    UiLabel {anchors.centerIn:parent;text:row.entry.kind==="fold"?row.entry.count+" lines the same. Click to show them.":"";textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#8fb8d4")}
                    MouseArea {id:foldArea;anchors.fill:parent;enabled:row.entry.kind==="fold";hoverEnabled:true;onClicked:view.open(row.entry.left)}
                }
                MouseArea {x:0;width:row.half;height:parent.height;enabled:row.differs;onClicked:view.at=row.entry.block}
                MouseArea {x:row.half+view.middle;width:row.half;height:parent.height;enabled:row.differs;onClicked:view.at=row.entry.block}
            }
        }
        ScrollBar {
            objectName:"CompareAcross";Layout.fillWidth:true;orientation:Qt.Horizontal;visible:view.mostAcross()>0
            readonly property real whole:Math.max(1,view.widest)
            size:Math.min(1,1-view.mostAcross()/whole);position:view.across/whole;policy:ScrollBar.AlwaysOn
            onPositionChanged:if(pressed)view.across=position*whole
        }
    }
}
