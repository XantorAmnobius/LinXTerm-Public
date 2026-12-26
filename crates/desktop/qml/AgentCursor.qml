import QtQuick

// Where an agent points, on the picture a person sees: LinXTerm's own blue arrow
// with "AI" beside it, and a ring where it clicks. It takes no input, and goes a while after the
// agent's last action. The pictures agents get have theirs drawn by linxterm_core::agent_picture.
Item {
    id:cursor
    objectName:"AgentCursor"
    width:0;height:0;z:60
    property bool shown:false
    // Left out while a picture is taken, which has its own.
    property bool covered:false
    property int clicks:0
    // Of what a poll returned last: an action is shown once.
    property int serial:-1
    visible:opacity>0 && !covered
    opacity:shown?1:0
    Behavior on opacity {NumberAnimation {duration:200}}
    Behavior on x {enabled:cursor.shown;NumberAnimation {duration:160;easing.type:Easing.OutCubic}}
    Behavior on y {enabled:cursor.shown;NumberAnimation {duration:160;easing.type:Easing.OutCubic}}
    Timer {id:leave;interval:10000;onTriggered:cursor.shown=false}
    function show(toX,toY,clicked){
        x=toX;y=toY;shown=true;leave.restart()
        if(clicked){clicks++;ripple.restart()}
    }
    function hide(){shown=false;leave.stop()}
    // For RDP and VNC, whose tabs ask where the agent points as they ask for the picture.
    property int lastClicks:0
    function follow(pointer,toX,toY){
        if(!pointer){if(shown)hide();serial=-1;return}
        if(pointer.serial===serial){x=toX;y=toY;return}
        const clicked=pointer.clicks!==lastClicks
        serial=pointer.serial;lastClicks=pointer.clicks
        show(toX,toY,clicked)
    }
    Rectangle {
        id:ring
        property real size:0
        x:-size/2;y:-size/2;width:size;height:size;radius:size/2;color:"transparent"
        border.width:3;border.color:"#1e6eff";opacity:0
        ParallelAnimation {
            id:ripple
            NumberAnimation {target:ring;property:"size";from:8;to:56;duration:450;easing.type:Easing.OutCubic}
            NumberAnimation {target:ring;property:"opacity";from:1;to:0;duration:450}
        }
    }
    Canvas {
        x:-3;y:-3;width:24;height:34
        onPaint:{
            const c=getContext("2d");c.reset();c.translate(3,3);c.lineJoin="round"
            const arrow=[[0,0],[0,23],[5.3,17.8],[9.2,26.6],[13,24.9],[9.2,16.4],[16.4,16.4]]
            c.beginPath();c.moveTo(arrow[0][0],arrow[0][1])
            for(let i=1;i<arrow.length;i++)c.lineTo(arrow[i][0],arrow[i][1])
            c.closePath()
            c.strokeStyle="#000000";c.lineWidth=4.5;c.stroke()
            c.strokeStyle="#ffffff";c.lineWidth=2.4;c.stroke()
            c.fillStyle="#1e6eff";c.fill()
        }
    }
    Rectangle {
        x:18;y:18;width:tag.implicitWidth+8;height:tag.implicitHeight+2;radius:3;color:"#1e6eff";border.color:"#ffffff"
        Text {id:tag;anchors.centerIn:parent;text:"AI";color:"#ffffff";font.pixelSize:11;font.bold:true}
    }
}
