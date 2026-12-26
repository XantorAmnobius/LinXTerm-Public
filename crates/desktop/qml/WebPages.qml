pragma Singleton
import QtQuick
// Makes the browser engine's pages for WebPlace.qml. A page belongs to the file whose function made it. Qt takes a
// Loader's page away from its QML engine at once and removes it a moment later, and an answer to a script that comes
// in between ends the whole program: QJSEngine::create without an engine, in Qt 6.12.1. Made here,
// a page belongs to something that is there as long as LinXTerm runs, and it stays whole until it is gone.
QtObject {
    /// What stopped the last page from being made.
    property string problem:""
    function make(file,parent,properties){
        const component=Qt.createComponent("qrc:/linxterm/"+file)
        const page=component.status===Component.Ready?component.createObject(parent,properties):null
        problem=page?"":component.errorString().trim()
        if(!page && problem.length)console.warn("A web page could not be made: "+problem)
        return page
    }
}
