#ifndef LINXTERM_RDP_AGENT_H
#define LINXTERM_RDP_AGENT_H
#include "agent_notes.h"
#include <QImage>
#include <QBuffer>
#include <QJsonObject>
#include <QJsonArray>
#include <QCryptographicHash>
#include <algorithm>
inline QJsonObject rdp_agent_image(const QImage& frame,const QJsonObject& options) {
    if(frame.isNull() || frame.width()>3840 || frame.height()>2160)return {{"ok",false},{"error","The remote desktop has no bounded frame available."}};
    const auto hash=QCryptographicHash::hash(QByteArrayView(reinterpret_cast<const char*>(frame.constBits()),frame.sizeInBytes()),QCryptographicHash::Sha256).toHex();
    QJsonObject result{{"ok",true},{"surface_width",frame.width()},{"surface_height",frame.height()},{"frame_hash",QString::fromLatin1(hash)}};
    if(!options.value("include_image").toBool(true))return result;
    const int maxWidth=std::clamp(options.value("max_width").toInt(1280),320,1920),maxHeight=std::clamp(options.value("max_height").toInt(800),200,1200);
    const auto notes=options.value("notes").toObject();
    const auto region=agent_notes_region(notes,QSizeF(frame.size())).toRect().intersected(frame.rect());
    if(region.isEmpty())return {{"ok",false},{"error","That part is outside the remote desktop."}};
    // Only a part is enlarged, at most four times.
    const bool part=region!=frame.rect();
    const QSize size=region.size().scaled(QSize(std::min(maxWidth,part?region.width()*4:region.width()),std::min(maxHeight,part?region.height()*4:region.height())),Qt::KeepAspectRatio).expandedTo(QSize(1,1));
    auto drawn=notes;
    drawn["region"]=QJsonObject{{"x",region.x()},{"y",region.y()},{"width",region.width()},{"height",region.height()}};
    result["region"]=drawn["region"];
    QImage image=(part?frame.copy(region):frame);
    if(image.size()!=size)image=image.scaled(size,Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
    QByteArray png;
    for(int attempt=0;attempt<5;++attempt){
        // Drawn on each size afresh, so that numbers stay readable on a picture made smaller.
        QImage shown=image;
        if(!notes.isEmpty())agent_notes_draw(shown,drawn);
        png.clear();QBuffer buffer(&png);buffer.open(QIODevice::WriteOnly);if(!shown.save(&buffer,"PNG"))break;
        if(png.size()<=2*1024*1024){result["image_data"]=QString::fromLatin1(png.toBase64());result["image_width"]=image.width();result["image_height"]=image.height();result["mime_type"]="image/png";return result;}
        image=image.scaled(image.size()*0.75,Qt::KeepAspectRatio,Qt::SmoothTransformation);
    }
    return {{"ok",false},{"error","The desktop image exceeds the bounded screenshot size."}};
}
#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <ole2.h>
namespace linxterm_rdp_agent {
inline HWND inner_window(HWND parent){
    HWND result=nullptr;
    EnumChildWindows(parent,[](HWND child,LPARAM data)->BOOL{wchar_t name[128]{};GetClassNameW(child,name,128);if(wcscmp(name,L"IHWindowClass")==0){*reinterpret_cast<HWND*>(data)=child;return FALSE;}return TRUE;},reinterpret_cast<LPARAM>(&result));
    return result;
}
// The tab whose desktop is on every screen, if one is: the control then draws in a window of its
// own, outside LinXTerm's. One tab at a time may be.
inline HWND& screens_host(){static HWND host=nullptr;return host;}
// That window: a top-level window of this thread that is not one of Qt's and holds the control's picture.
inline HWND screens_window(){
    HWND result=nullptr;
    EnumThreadWindows(GetCurrentThreadId(),[](HWND top,LPARAM data)->BOOL{
        wchar_t name[128]{};GetClassNameW(top,name,128);
        if(wcsncmp(name,L"Qt",2)==0)return TRUE;
        const auto inner=inner_window(top);
        if(inner){*reinterpret_cast<HWND*>(data)=inner;return FALSE;}
        return TRUE;},reinterpret_cast<LPARAM>(&result));
    return result;
}
inline HWND input_window(HWND host){
    if(const auto inside=inner_window(host))return inside;
    return host && host==screens_host()?screens_window():nullptr;
}
inline QSize surface_size(HWND host){RECT rect{};const auto window=input_window(host);if(window && GetClientRect(window,&rect))return QSize(rect.right,rect.bottom);return {};}
// The window the control draws its picture in, inside the tab: larger than the tab when the picture is cut off.
inline QSize picture_size(HWND host){
    QSize result;
    EnumChildWindows(host,[](HWND child,LPARAM data)->BOOL{wchar_t name[64]{};GetClassNameW(child,name,64);RECT rect{};
        if(wcscmp(name,L"OPWindowClass")==0 && IsWindowVisible(child) && GetClientRect(child,&rect)){auto* size=reinterpret_cast<QSize*>(data);*size=size->expandedTo(QSize(rect.right,rect.bottom));}return TRUE;},reinterpret_cast<LPARAM>(&result));
    return result;
}
inline bool available(HWND host){
    if(host && host==screens_host() && !inner_window(host)){const auto window=screens_window();return window && IsWindowVisible(window) && !IsIconic(GetAncestor(window,GA_ROOT));}
    return IsWindowVisible(host) && !IsIconic(GetAncestor(host,GA_ROOT));
}
inline QImage capture(IDispatch* control,HWND host){
    const auto window=input_window(host);const auto size=surface_size(host);if(!window || !available(host) || size.isEmpty() || size.width()>3840 || size.height()>2160)return {};
    HDC dc=CreateCompatibleDC(nullptr);if(!dc)return {};
    BITMAPINFO info{};info.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);info.bmiHeader.biWidth=size.width();info.bmiHeader.biHeight=-size.height();info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;info.bmiHeader.biCompression=BI_RGB;
    void* pixels=nullptr;HBITMAP bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&pixels,nullptr,0);if(!bitmap){DeleteDC(dc);return {};}
    const auto old=SelectObject(dc,bitmap);memset(pixels,0,size.width()*size.height()*4);
    // Target only the owned RDP child. Never sample the local screen DC.
    const bool printed=PrintWindow(window,dc,PW_CLIENTONLY|2)!=FALSE;
    QImage image;if(printed)image=QImage(static_cast<uchar*>(pixels),size.width(),size.height(),QImage::Format_RGB32).copy();
    bool varied=false;if(!image.isNull()){const auto first=image.pixel(0,0);for(int y=0;y<image.height() && !varied;y+=7)for(int x=0;x<image.width();x+=7)if(image.pixel(x,y)!=first){varied=true;break;}}
    if(!varied){IViewObject* view=nullptr;if(SUCCEEDED(control->QueryInterface(IID_IViewObject,reinterpret_cast<void**>(&view)))){RECTL rect{0,0,size.width(),size.height()};const auto hr=view->Draw(DVASPECT_CONTENT,-1,nullptr,nullptr,nullptr,dc,&rect,nullptr,nullptr,0);view->Release();if(SUCCEEDED(hr))image=QImage(static_cast<uchar*>(pixels),size.width(),size.height(),QImage::Format_RGB32).copy();}}
    SelectObject(dc,old);DeleteObject(bitmap);DeleteDC(dc);return image;
}
inline HRESULT send_keys(IDispatch* control,const QJsonArray& events){
    static const IID iid={0x2f079c4c,0x87b2,0x4afd,{0x97,0xab,0x20,0xcd,0xb4,0x30,0x38,0xae}};
    IUnknown* object=nullptr;ITypeInfo *main=nullptr,*type=nullptr;ITypeLib* library=nullptr;UINT index=0;
    auto hr=control->QueryInterface(iid,reinterpret_cast<void**>(&object));if(SUCCEEDED(hr))hr=control->GetTypeInfo(0,LOCALE_USER_DEFAULT,&main);if(SUCCEEDED(hr))hr=main->GetContainingTypeLib(&library,&index);if(SUCCEEDED(hr))hr=library->GetTypeInfoOfGuid(iid,&type);
    if(library)library->Release();if(main)main->Release();
    if(SUCCEEDED(hr)){
        TYPEATTR* attr=nullptr;hr=type->GetTypeAttr(&attr);int offset=-1;
        if(SUCCEEDED(hr)){for(UINT i=0;i<attr->cFuncs;++i){FUNCDESC* f=nullptr;if(FAILED(type->GetFuncDesc(i,&f)))continue;BSTR name=nullptr;type->GetDocumentation(f->memid,&name,nullptr,nullptr,nullptr);if(name && wcscmp(name,L"SendKeys")==0 && f->cParams==3 && f->oVft>=0 && f->oVft+sizeof(void*)<=attr->cbSizeVft)offset=f->oVft;SysFreeString(name);type->ReleaseFuncDesc(f);}type->ReleaseTypeAttr(attr);}
        if(offset<0)hr=E_NOINTERFACE;else{
            VARIANT_BOOL up[20]{};LONG data[20]{};int count=0;
            for(const auto& item:events){const auto e=item.toObject();if(e.value("op")!="scan" || count>=20){hr=E_INVALIDARG;break;}const auto code=e.value("code").toInt();const bool down=e.value("down").toBool();up[count]=down?VARIANT_FALSE:VARIANT_TRUE;// The installed control consumes scan codes with bit 8 for extended keys;
            // up/down is carried separately.
            data[count]=code;++count;}
            if(SUCCEEDED(hr)){using Send=HRESULT(STDMETHODCALLTYPE*)(IUnknown*,LONG,VARIANT_BOOL*,LONG*);auto** table=*reinterpret_cast<void***>(object);hr=reinterpret_cast<Send>(table[offset/sizeof(void*)])(object,count,up,data);}
        }
    }
    if(type)type->Release();if(object)object->Release();return hr;
}
inline HRESULT input(IDispatch* control,HWND host,const QJsonArray& events,bool validateOnly=false){
    if(!available(host))return E_ACCESSDENIED;const auto window=input_window(host);if(!window)return E_NOINTERFACE;
    struct Focus {HWND previous;explicit Focus(HWND window):previous(GetFocus()){SetFocus(window);}~Focus(){if(previous && IsWindow(previous))SetFocus(previous);}} focus(window);
    if(validateOnly && (events.isEmpty() || events.first().toObject().value("op")!="text"))return S_OK;
    if(!events.isEmpty() && events.first().toObject().value("op")=="scan")return send_keys(control,events);
    const auto began=GetTickCount64();
    for(const auto& item:events){if(GetTickCount64()-began>1000)return HRESULT_FROM_WIN32(ERROR_TIMEOUT);const auto e=item.toObject();const auto op=e.value("op").toString();
        if(op=="text"){
            const auto text=e.value("text").toString();const auto layout=GetKeyboardLayout(GetWindowThreadProcessId(window,nullptr));
            QJsonArray batches;bool previousCR=false;
            for(auto c:text){
                if(c=='\n' && previousCR){previousCR=false;continue;}previousCR=c=='\r';
                SHORT key=0;UINT code=0,modifiers=0;
                if(c=='\r' || c=='\n')code=0x1c;else if(c=='\t')code=0xf;
                else{key=VkKeyScanExW(c.unicode(),layout);if(key==-1)return HRESULT_FROM_WIN32(ERROR_NO_UNICODE_TRANSLATION);modifiers=UINT(key>>8)&7;const UINT scan=MapVirtualKeyExW(UINT(key)&0xff,MAPVK_VK_TO_VSC_EX,layout);code=(scan&0xffu)|((scan&0xff00u)?0x100u:0u);if(!code)return HRESULT_FROM_WIN32(ERROR_NO_UNICODE_TRANSLATION);}
                QJsonArray keys;const auto push=[&](UINT sc,bool down){keys.append(QJsonObject{{"op","scan"},{"code",int(sc)},{"down",down}});};
                if(modifiers&2)push(0x1d,true);if(modifiers&4)push(0x38,true);if(modifiers&1)push(0x2a,true);push(code,true);push(code,false);if(modifiers&1)push(0x2a,false);if(modifiers&4)push(0x38,false);if(modifiers&2)push(0x1d,false);batches.append(keys);
            }
            // Validate the entire string before sending anything. Never touch the
            // host clipboard or inject global host keyboard events for text.
            if(validateOnly)return S_OK;
            // A busy connection can refuse a batch outright (E_FAIL, nothing taken); it is offered
            // again a few times after a moment, with the focus put back, before giving up.
            for(const auto& batch:batches){if(GetTickCount64()-began>3000)return HRESULT_FROM_WIN32(ERROR_TIMEOUT);HRESULT hr=send_keys(control,batch.toArray());for(int retry=0;hr==E_FAIL && retry<5;++retry){Sleep(40);SetFocus(window);hr=send_keys(control,batch.toArray());}if(FAILED(hr))return hr;}
        }
        else{const auto point=MAKELPARAM(e.value("x").toInt(),e.value("y").toInt());
            if(op=="move"){const auto held=e.value("held_button").toInt();SendMessageW(window,WM_MOUSEMOVE,held==1?MK_LBUTTON:held==2?MK_RBUTTON:held==4?MK_MBUTTON:0,point);}
            else if(op=="button"){const int button=e.value("button").toInt();const bool down=e.value("down").toBool();const UINT message=button==1?(down?WM_LBUTTONDOWN:WM_LBUTTONUP):button==2?(down?WM_RBUTTONDOWN:WM_RBUTTONUP):(down?WM_MBUTTONDOWN:WM_MBUTTONUP);const auto flag=down?(button==1?MK_LBUTTON:button==2?MK_RBUTTON:MK_MBUTTON):0;SendMessageW(window,message,flag,point);}
            else if(op=="wheel"){POINT p{e.value("x").toInt(),e.value("y").toInt()};ClientToScreen(window,&p);SendMessageW(window,WM_MOUSEWHEEL,MAKEWPARAM(0,short(e.value("delta").toInt())),MAKELPARAM(p.x,p.y));}
            else return E_INVALIDARG;
        }
    }return S_OK;
}
}
#endif
#endif
