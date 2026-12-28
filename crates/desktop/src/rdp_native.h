#ifndef LINXTERM_RDP_NATIVE_H
#define LINXTERM_RDP_NATIVE_H
#include "window_tools.h"
#include "native_glass.h"
#include "rdp_linux.h"
#include "rdp_display.h"
#include "rdp_agent.h"
#include <QtMath>
#include <QTimer>
#include <QVector>
#include <QRect>
#include <QDir>
#include <QCoreApplication>
#include <QStringList>
#include <algorithm>
#include <QFile>
#include <QJsonArray>
#include <QSaveFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <map>
#include <memory>
#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <dbghelp.h>
#include <ole2.h>
#include <ocidl.h>

// A control created and owned by LinXTerm, never an external mstsc window.
// All COM and HWND operations run on the Qt GUI thread.
namespace linxterm_rdp {
// A diagnostic for crashes that leave no report: with LINXTERM_CRASH_TRACE naming a file, the first
// access violation writes its call stack there, with function names when the program's symbols are beside it.
// Nothing changes without the variable.
inline LONG CALLBACK crashTrace(EXCEPTION_POINTERS* info) {
    if (info->ExceptionRecord->ExceptionCode!=EXCEPTION_ACCESS_VIOLATION) return EXCEPTION_CONTINUE_SEARCH;
    static LONG once=0; if (InterlockedExchange(&once,1)) return EXCEPTION_CONTINUE_SEARCH;
    const QByteArray path=qgetenv("LINXTERM_CRASH_TRACE");
    FILE* out=nullptr; if (fopen_s(&out,path.constData(),"w")!=0 || !out) return EXCEPTION_CONTINUE_SEARCH;
    const HMODULE help=LoadLibraryExW(L"dbghelp.dll",nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    using SetOptions=DWORD (WINAPI*)(DWORD); using Initialize=BOOL (WINAPI*)(HANDLE,PCSTR,BOOL);
    using Walk=BOOL (WINAPI*)(DWORD,HANDLE,HANDLE,LPSTACKFRAME64,PVOID,PREAD_PROCESS_MEMORY_ROUTINE64,PFUNCTION_TABLE_ACCESS_ROUTINE64,PGET_MODULE_BASE_ROUTINE64,PTRANSLATE_ADDRESS_ROUTINE64);
    using FromAddr=BOOL (WINAPI*)(HANDLE,DWORD64,PDWORD64,PSYMBOL_INFO); using LineFromAddr=BOOL (WINAPI*)(HANDLE,DWORD64,PDWORD,PIMAGEHLP_LINE64);
    const auto setOptions=help?reinterpret_cast<SetOptions>(GetProcAddress(help,"SymSetOptions")):nullptr;
    const auto initialize=help?reinterpret_cast<Initialize>(GetProcAddress(help,"SymInitialize")):nullptr;
    const auto walk=help?reinterpret_cast<Walk>(GetProcAddress(help,"StackWalk64")):nullptr;
    const auto fromAddr=help?reinterpret_cast<FromAddr>(GetProcAddress(help,"SymFromAddr")):nullptr;
    const auto lineFromAddr=help?reinterpret_cast<LineFromAddr>(GetProcAddress(help,"SymGetLineFromAddr64")):nullptr;
    const auto tableAccess=help?reinterpret_cast<PFUNCTION_TABLE_ACCESS_ROUTINE64>(GetProcAddress(help,"SymFunctionTableAccess64")):nullptr;
    const auto moduleBase=help?reinterpret_cast<PGET_MODULE_BASE_ROUTINE64>(GetProcAddress(help,"SymGetModuleBase64")):nullptr;
    const HANDLE process=GetCurrentProcess(), thread=GetCurrentThread();
    fprintf(out,"access violation at %016llx, %s address %016llx\n",reinterpret_cast<unsigned long long>(info->ExceptionRecord->ExceptionAddress),
        info->ExceptionRecord->ExceptionInformation[0]?"writing":"reading",static_cast<unsigned long long>(info->ExceptionRecord->ExceptionInformation[1]));
    if (setOptions && initialize && walk && fromAddr && tableAccess && moduleBase) {
        setOptions(0x2|0x10|0x4); initialize(process,nullptr,TRUE);
        CONTEXT context=*info->ContextRecord; STACKFRAME64 frame{};
        frame.AddrPC.Offset=context.Rip; frame.AddrPC.Mode=AddrModeFlat; frame.AddrFrame.Offset=context.Rbp; frame.AddrFrame.Mode=AddrModeFlat; frame.AddrStack.Offset=context.Rsp; frame.AddrStack.Mode=AddrModeFlat;
        for (int depth=0; depth<48 && walk(IMAGE_FILE_MACHINE_AMD64,process,thread,&frame,&context,nullptr,tableAccess,moduleBase,nullptr); ++depth) {
            alignas(SYMBOL_INFO) char buffer[sizeof(SYMBOL_INFO)+512]{}; auto* symbol=reinterpret_cast<SYMBOL_INFO*>(buffer); symbol->SizeOfStruct=sizeof(SYMBOL_INFO); symbol->MaxNameLen=511;
            DWORD64 displacement=0; IMAGEHLP_LINE64 line{}; line.SizeOfStruct=sizeof(line); DWORD lineDisplacement=0;
            char module[MAX_PATH]{}; const DWORD64 base=moduleBase(process,frame.AddrPC.Offset); if (base) GetModuleFileNameA(reinterpret_cast<HMODULE>(base),module,MAX_PATH);
            fprintf(out,"%2d %016llx %s %s",depth,static_cast<unsigned long long>(frame.AddrPC.Offset),strrchr(module,'\\')?strrchr(module,'\\')+1:module,fromAddr(process,frame.AddrPC.Offset,&displacement,symbol)?symbol->Name:"?");
            if (lineFromAddr && lineFromAddr(process,frame.AddrPC.Offset,&lineDisplacement,&line)) fprintf(out,"  %s:%lu",line.FileName,line.LineNumber);
            fprintf(out,"\n");
        }
    }
    fclose(out);
    return EXCEPTION_CONTINUE_SEARCH;
}
inline VARIANT number(long n) { VARIANT v; VariantInit(&v); v.vt=VT_I4; v.lVal=n; return v; }
inline VARIANT boolVariant(bool b) { VARIANT v; VariantInit(&v); v.vt=VT_BOOL; v.boolVal=b?VARIANT_TRUE:VARIANT_FALSE; return v; }
inline VARIANT string(const QString& s) { VARIANT v; VariantInit(&v); v.vt=VT_BSTR; v.bstrVal=SysAllocStringLen(reinterpret_cast<const OLECHAR*>(s.utf16()),UINT(s.size())); return v; }
inline HRESULT invoke(IDispatch* object, const wchar_t* name, WORD flags, VARIANT* args=nullptr, UINT count=0, VARIANT* result=nullptr) {
    if (!object) return E_POINTER;
    auto mutableName=const_cast<LPOLESTR>(name); DISPID id;
    HRESULT hr=object->GetIDsOfNames(IID_NULL,&mutableName,1,LOCALE_USER_DEFAULT,&id);
    if (FAILED(hr)) return hr;
    DISPID put=DISPID_PROPERTYPUT; DISPPARAMS parameters{args, flags==DISPATCH_PROPERTYPUT?&put:nullptr,count,flags==DISPATCH_PROPERTYPUT?1u:0u};
    EXCEPINFO exception{};
    hr=object->Invoke(id,IID_NULL,LOCALE_USER_DEFAULT,flags,&parameters,result,&exception,nullptr);
    if(hr==DISP_E_EXCEPTION && FAILED(exception.scode))hr=exception.scode;
    SysFreeString(exception.bstrSource); SysFreeString(exception.bstrDescription); SysFreeString(exception.bstrHelpFile);
    return hr;
}
// IMsRdpExtendedSettings: where the control takes the scale it tells the server at connection.
struct __declspec(uuid("302D8188-0052-4807-806A-362B628F9AC5")) LinxRdpExtendedSettings : IUnknown {
    virtual HRESULT __stdcall put_Property(BSTR name, VARIANT* value)=0;
    virtual HRESULT __stdcall get_Property(BSTR name, VARIANT* value)=0;
};
inline HRESULT linxterm_rdp_scale(IDispatch* control,int desktop,int device) {
    LinxRdpExtendedSettings* settings=nullptr;
    HRESULT hr=control->QueryInterface(__uuidof(LinxRdpExtendedSettings),reinterpret_cast<void**>(&settings));
    if(FAILED(hr)) return hr;
    for(const auto& [name,amount]:{std::pair{L"DesktopScaleFactor",desktop},std::pair{L"DeviceScaleFactor",device}}) {
        VARIANT v;VariantInit(&v);v.vt=VT_UI4;v.ulVal=ULONG(amount);
        BSTR key=SysAllocString(name);
        const HRESULT set=settings->put_Property(key,&v);
        SysFreeString(key);
        if(FAILED(set)){hr=set;break;}
    }
    settings->Release();
    return hr;
}
inline HRESULT put(IDispatch* object, const wchar_t* name, VARIANT value) {
    const auto hr=invoke(object,name,DISPATCH_PROPERTYPUT,&value,1);
    if (value.vt==VT_BSTR && value.bstrVal) SecureZeroMemory(value.bstrVal,SysStringByteLen(value.bstrVal));
    VariantClear(&value); return hr;
}
inline IDispatch* child(IDispatch* object, const wchar_t* name) {
    VARIANT value; VariantInit(&value);
    if (FAILED(invoke(object,name,DISPATCH_PROPERTYGET,nullptr,0,&value))) return nullptr;
    IDispatch* result=nullptr;
    if (value.vt==VT_DISPATCH && value.pdispVal) { result=value.pdispVal; result->AddRef(); }
    VariantClear(&value); return result;
}
inline long getNumber(IDispatch* object, const wchar_t* name) {
    VARIANT value,converted; VariantInit(&value); VariantInit(&converted); long result=0;
    // Connected is a SHORT, while disconnect reasons are LONGs. Coerce both.
    if (SUCCEEDED(invoke(object,name,DISPATCH_PROPERTYGET,nullptr,0,&value)) && SUCCEEDED(VariantChangeType(&converted,&value,0,VT_I4))) result=converted.lVal;
    VariantClear(&converted); VariantClear(&value); return result;
}
inline QString failure(HRESULT hr) { return QStringLiteral("RDP control error 0x%1").arg(quint32(hr),8,16,QChar('0')); }
inline const IID& eventIid() { static const IID id={0x336d5562,0xefa8,0x482e,{0x8c,0xb3,0xc5,0xc0,0xfc,0x7a,0x7d,0xb6}}; return id; }
inline HRESULT setAccount(IDispatch* control,QString username,QString domain) {
    // Match the Linux adapter and the sign-in dialog's DOMAIN\username format.
    const auto separator=username.indexOf('\\');
    if(separator>=0){domain=username.left(separator);username=username.mid(separator+1);}
    auto hr=put(control,L"Domain",string(domain));
    if(SUCCEEDED(hr))hr=put(control,L"UserName",string(username));
    return hr;
}

// These properties belong to an IUnknown interface, not the control's IDispatch.
// Use the installed control's type information to call its documented vtable;
// never guess slots or require a generated, OS-version-specific COM header.
struct CredentialInterface {
    IUnknown* object=nullptr;
    ITypeInfo* type=nullptr;
    HRESULT result=E_NOINTERFACE;
    QString operation=QStringLiteral("native credential interface");
    explicit CredentialInterface(IDispatch* control) {
        static const IID iid={0x4f6996d5,0xd7b1,0x412c,{0xb0,0xff,0x06,0x37,0x18,0x56,0x69,0x07}};
        ITypeInfo* mainType=nullptr; ITypeLib* library=nullptr; UINT index=0;
        // A control already released (a tab closing, or LinXTerm quitting) has no interface to give.
        if(!control){result=E_POINTER;return;}
        result=control->QueryInterface(iid,reinterpret_cast<void**>(&object));
        if(SUCCEEDED(result)) result=control->GetTypeInfo(0,LOCALE_USER_DEFAULT,&mainType);
        if(SUCCEEDED(result)) result=mainType->GetContainingTypeLib(&library,&index);
        if(SUCCEEDED(result)) result=library->GetTypeInfoOfGuid(iid,&type);
        if(library) library->Release();
        if(mainType) mainType->Release();
    }
    CredentialInterface(const CredentialInterface&)=delete;
    CredentialInterface& operator=(const CredentialInterface&)=delete;
    ~CredentialInterface(){if(type)type->Release();if(object)object->Release();}
    HRESULT call(const wchar_t* name,WORD flags,VARIANT* argument=nullptr,VARIANT* output=nullptr) {
        operation=QString::fromWCharArray(name);
        if(FAILED(result)) return result;
        auto mutableName=const_cast<LPOLESTR>(name);MEMBERID member=0;
        auto hr=type->GetIDsOfNames(&mutableName,1,&member);
        if(FAILED(hr))return hr;
        DISPID putId=DISPID_PROPERTYPUT;const bool writing=flags==DISPATCH_PROPERTYPUT;
        DISPPARAMS parameters{argument,writing?&putId:nullptr,argument?1u:0u,writing?1u:0u};
        EXCEPINFO exception{};UINT error=0;
        hr=type->Invoke(object,member,flags,&parameters,output,&exception,&error);
        if(hr==DISP_E_EXCEPTION && FAILED(exception.scode))hr=exception.scode;
        SysFreeString(exception.bstrSource);SysFreeString(exception.bstrDescription);SysFreeString(exception.bstrHelpFile);
        return hr;
    }
    HRESULT disablePrompts() {
        for(const auto* name:{L"PromptForCredentials",L"PromptForCredsOnClient",L"AllowPromptingForCredentials"}) {
            auto no=boolVariant(false);auto hr=call(name,DISPATCH_PROPERTYPUT,&no);
            if(FAILED(hr))return hr;
            VARIANT current;VariantInit(&current);
            hr=call(name,DISPATCH_PROPERTYGET,nullptr,&current);
            const bool disabled=SUCCEEDED(hr) && current.vt==VT_BOOL && current.boolVal==VARIANT_FALSE;
            VariantClear(&current);
            if(!disabled)return FAILED(hr)?hr:E_UNEXPECTED;
        }
        return S_OK;
    }
    HRESULT setPassword(const QString& password) {
        auto secret=string(password);const auto hr=call(L"ClearTextPassword",DISPATCH_PROPERTYPUT,&secret);
        if(secret.bstrVal)SecureZeroMemory(secret.bstrVal,SysStringByteLen(secret.bstrVal));
        VariantClear(&secret);return hr;
    }
};

// Letters LinXTerm mapped, with the process that owns them, so a letter left by a
// LinXTerm that stopped unexpectedly is removed when LinXTerm next shares a folder.
namespace shared_drives {
inline QString file() {
    auto folder=qEnvironmentVariable("LINXTERM_DATA_DIR");
    if(folder.isEmpty())folder=qEnvironmentVariable("LOCALAPPDATA")+"/LinXTerm";
    QDir().mkpath(folder);
    return folder+"/rdp-shared-drives.json";
}
inline QJsonArray read() {
    QFile input(file());
    if(!input.open(QIODevice::ReadOnly))return {};
    return QJsonDocument::fromJson(input.readAll()).array();
}
inline void write(const QJsonArray& entries) {
    if(entries.isEmpty()){QFile::remove(file());return;}
    QSaveFile output(file());
    if(output.open(QIODevice::WriteOnly)){output.write(QJsonDocument(entries).toJson(QJsonDocument::Compact));output.commit();}
}
inline bool alive(DWORD process) {
    if(process==GetCurrentProcessId())return true;
    HANDLE handle=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,FALSE,process);
    if(!handle)return GetLastError()==ERROR_ACCESS_DENIED;
    DWORD code=0;const bool running=GetExitCodeProcess(handle,&code) && code==STILL_ACTIVE;
    CloseHandle(handle);return running;
}
// Removes only a letter that still points at the recorded folder.
inline void removeIfOurs(wchar_t letter,const std::wstring& target) {
    const wchar_t device[3]={letter,L':',0};wchar_t current[MAX_PATH+8]{};
    if(!QueryDosDeviceW(device,current,MAX_PATH+8))return;
    if(_wcsicmp(current,(L"\\??\\"+target).c_str())==0)
        DefineDosDeviceW(DDD_REMOVE_DEFINITION|DDD_EXACT_MATCH_ON_REMOVE,device,target.c_str());
}
inline void sweep() {
    static bool done=false;if(done)return;done=true;
    QJsonArray kept;
    for(const auto& value:read()) {
        const auto entry=value.toObject();
        const auto letter=entry.value("letter").toString();
        if(letter.size()!=1)continue;
        if(alive(DWORD(entry.value("process").toDouble()))){kept.append(entry);continue;}
        removeIfOurs(letter.at(0).unicode(),entry.value("target").toString().toStdWString());
    }
    write(kept);
}
inline void remember(wchar_t letter,const std::wstring& target,bool add) {
    QJsonArray kept;
    for(const auto& value:read())
        if(value.toObject().value("letter").toString()!=QString(QChar(letter)))kept.append(value);
    if(add)kept.append(QJsonObject{{"letter",QString(QChar(letter))},{"target",QString::fromStdWString(target)},{"process",double(GetCurrentProcessId())}});
    write(kept);
}
}

// The control shares whole drives, not folders. A chosen folder becomes a drive letter
// for this tab while it lives, and only that drive is shared.
struct SharedDrive {
    wchar_t letter=0;
    std::wstring target;
    SharedDrive()=default;
    SharedDrive(const SharedDrive&)=delete;
    SharedDrive& operator=(const SharedDrive&)=delete;
    ~SharedDrive(){release();}
    QString name() const {return letter?QString(QChar(letter))+":":QString();}
    void release() {
        if(!letter)return;
        const wchar_t device[3]={letter,L':',0};
        DefineDosDeviceW(DDD_REMOVE_DEFINITION|DDD_EXACT_MATCH_ON_REMOVE,device,target.c_str());
        shared_drives::remember(letter,target,false);
        letter=0;target.clear();
    }
    QString map(const QString& folder) {
        if(letter)return {};
        shared_drives::sweep();
        const auto native=QDir::toNativeSeparators(QDir::cleanPath(folder));
        const auto attributes=GetFileAttributesW(reinterpret_cast<LPCWSTR>(native.utf16()));
        if(attributes==INVALID_FILE_ATTRIBUTES || !(attributes&FILE_ATTRIBUTE_DIRECTORY))
            return QStringLiteral("The shared folder %1 does not exist. Choose another in the session's settings.").arg(native);
        const DWORD used=GetLogicalDrives();
        for(wchar_t candidate=L'Z';candidate>=L'G';--candidate) {
            if(used&(1u<<(candidate-L'A')))continue;
            const wchar_t device[3]={candidate,L':',0};wchar_t existing[MAX_PATH];
            if(QueryDosDeviceW(device,existing,MAX_PATH))continue;
            const auto path=native.toStdWString();
            if(!DefineDosDeviceW(0,device,path.c_str()))return failure(HRESULT_FROM_WIN32(GetLastError()));
            letter=candidate;target=path;shared_drives::remember(letter,target,true);return {};
        }
        return QStringLiteral("No drive letter is free to share the folder.");
    }
};

// A COM object described by the control's own type library, called through that description.
struct TypedObject {
    IUnknown* object=nullptr;
    ITypeInfo* type=nullptr;
    HRESULT result=E_NOINTERFACE;
    TypedObject(IUnknown* from,const IID& iid,ITypeLib* library) {
        if(!from||!library)return;
        result=from->QueryInterface(iid,reinterpret_cast<void**>(&object));
        if(SUCCEEDED(result))result=library->GetTypeInfoOfGuid(iid,&type);
    }
    TypedObject(const TypedObject&)=delete;
    TypedObject& operator=(const TypedObject&)=delete;
    ~TypedObject(){if(type)type->Release();if(object)object->Release();}
    HRESULT call(const wchar_t* name,WORD flags,VARIANT* argument=nullptr,VARIANT* output=nullptr) {
        if(FAILED(result))return result;
        auto mutableName=const_cast<LPOLESTR>(name);MEMBERID member=0;
        auto hr=type->GetIDsOfNames(&mutableName,1,&member);
        if(FAILED(hr))return hr;
        DISPID putId=DISPID_PROPERTYPUT;const bool writing=flags==DISPATCH_PROPERTYPUT;
        DISPPARAMS parameters{argument,writing?&putId:nullptr,argument?1u:0u,writing?1u:0u};
        EXCEPINFO exception{};UINT error=0;
        hr=type->Invoke(object,member,flags,&parameters,output,&exception,&error);
        if(hr==DISP_E_EXCEPTION && FAILED(exception.scode))hr=exception.scode;
        SysFreeString(exception.bstrSource);SysFreeString(exception.bstrDescription);SysFreeString(exception.bstrHelpFile);
        return hr;
    }
};

extern "C" void linxterm_rdp_channel_expect(const char* tab);
extern "C" void linxterm_rdp_channel_forget(const char* tab);

// Share exactly these drives and no others, including drives connected later.
inline QString shareOnly(IDispatch* control,const QStringList& drives,bool every=false) {
    static const IID nonScriptable={0x4f6996d5,0xd7b1,0x412c,{0xb0,0xff,0x06,0x37,0x18,0x56,0x69,0x07}};
    static const IID collectionIid={0x7ff17599,0xda2c,0x4677,{0xad,0x35,0xf6,0x0c,0x04,0xfe,0x15,0x85}};
    static const IID driveIid={0xd28b5458,0xf694,0x47a8,{0x8e,0x61,0x40,0x35,0x6a,0x76,0x7e,0x46}};
    ITypeInfo* mainType=nullptr;ITypeLib* library=nullptr;UINT index=0;
    auto hr=control->GetTypeInfo(0,LOCALE_USER_DEFAULT,&mainType);
    if(SUCCEEDED(hr))hr=mainType->GetContainingTypeLib(&library,&index);
    if(mainType)mainType->Release();
    if(FAILED(hr))return QStringLiteral("Folder sharing is unavailable in this Windows RDP control: %1").arg(failure(hr));
    QString error;
    {
        TypedObject settings(control,nonScriptable,library);
        auto no=boolVariant(every);
        hr=settings.call(L"RedirectDynamicDrives",DISPATCH_PROPERTYPUT,&no);
        if(SUCCEEDED(hr)){no=boolVariant(false);settings.call(L"ShowRedirectionWarningDialog",DISPATCH_PROPERTYPUT,&no);}
        VARIANT found;VariantInit(&found);
        if(SUCCEEDED(hr))hr=settings.call(L"DriveCollection",DISPATCH_PROPERTYGET,nullptr,&found);
        IUnknown* raw=SUCCEEDED(hr)&&(found.vt==VT_UNKNOWN||found.vt==VT_DISPATCH)?found.punkVal:nullptr;
        TypedObject collection(raw,collectionIid,library);
        VariantClear(&found);
        if(SUCCEEDED(hr))hr=collection.result;
        auto rescan=boolVariant(false);
        if(SUCCEEDED(hr))hr=collection.call(L"RescanDrives",DISPATCH_METHOD,&rescan);
        VARIANT count;VariantInit(&count);
        if(SUCCEEDED(hr))hr=collection.call(L"DriveCount",DISPATCH_PROPERTYGET,nullptr,&count);
        if(SUCCEEDED(hr))hr=VariantChangeType(&count,&count,0,VT_UI4);
        int shared=0;
        for(ULONG i=0;SUCCEEDED(hr)&&i<count.ulVal;++i) {
            VARIANT which;VariantInit(&which);which.vt=VT_UI4;which.ulVal=i;
            VARIANT item;VariantInit(&item);
            hr=collection.call(L"DriveByIndex",DISPATCH_PROPERTYGET,&which,&item);
            IUnknown* itemRaw=SUCCEEDED(hr)&&(item.vt==VT_UNKNOWN||item.vt==VT_DISPATCH)?item.punkVal:nullptr;
            TypedObject driveObject(itemRaw,driveIid,library);VariantClear(&item);
            if(SUCCEEDED(hr))hr=driveObject.result;
            VARIANT name;VariantInit(&name);
            if(SUCCEEDED(hr))hr=driveObject.call(L"Name",DISPATCH_PROPERTYGET,nullptr,&name);
            const QString label=SUCCEEDED(hr)&&name.vt==VT_BSTR?QString::fromWCharArray(name.bstrVal):QString();
            VariantClear(&name);
            const bool ours=std::any_of(drives.begin(),drives.end(),[&](const QString& drive){return label.contains(drive,Qt::CaseInsensitive);});
            auto state=boolVariant(ours || every);
            if(SUCCEEDED(hr))hr=driveObject.call(L"RedirectionState",DISPATCH_PROPERTYPUT,&state);
            if(SUCCEEDED(hr)&&ours)++shared;
        }
        if(FAILED(hr))error=QStringLiteral("Cannot choose the drive to share: %1").arg(failure(hr));
        else if(shared!=drives.size())error=QStringLiteral("The Windows RDP control did not list the shared drives %1.").arg(drives.join(", "));
    }
    library->Release();
    return error;
}

struct Session final : IDispatch {
    LONG references=1;
    bool closing=false;
    HWND host=nullptr;
    IUnknown* container=nullptr;
    IDispatch* control=nullptr;
    IConnectionPoint* point=nullptr;
    DWORD cookie=0;
    QString state=QStringLiteral("ready");
    QString message=QStringLiteral("Ready to connect. Passwords are kept only for this connection.");
    QString domain, sharedFolder;
    SharedDrive sharedDrive, helperDrive;
    bool fileHelper=false;
    QByteArray channelTab;
    bool dynamic=false, fit=true, credentialPromptsDisabled=false;
    // The scale chosen for the session, 0 for this display's; what was sent; and the layout.
    int remoteScale=0, desktopScale=100, deviceScale=100;
    QString keyboardLayout;
    QSize target{1280,720}, sentSize, remoteSize, agentSize;
    // A fixed remote desktop size the session chose; empty takes the tab's size.
    QSize fixedSize;
    bool allDrives=false;
    bool overlaid=false; QVector<NativeHole> holes;
    ULONGLONG targetChanged=0,lastAttempt=0;
    HRESULT resizeResult=S_OK;
    int resizeAttempts=0,targetAttempts=0;
    /// Whether the remote computer takes the sizes asked for here. KDE's server, for one, shows the
    /// screen it has, in that screen's own size: it agrees to the size at connection, and a second later has its own.
    bool followed=false;
    bool keepsSize() const {
        if(!remoteSize.isValid() || (state!="connected" && state!="logged_on"))return false;
        if(!dynamic)return true;
        // Told of every screen while connecting, one that follows can start as large as them all, for a moment.
        return !followed && GetTickCount64()-connectedAt>=1500 && remoteSize!=QSize(GetSystemMetrics(SM_CXVIRTUALSCREEN),GetSystemMetrics(SM_CYVIRTUALSCREEN));
    }
    /// The control works out how to shrink the picture only when its window changes size. A desktop that takes its own
    /// size after connecting was drawn as large as it is, cut off by the tab, until the person changed the size of
    /// LinXTerm's window (seen with KDE's server, 27 December 2026). So a picture still too large is looked for, and
    /// the window made a pixel narrower for a moment, three times at most after each change.
    int refits=0;
    ULONGLONG refitAt=0;
    void refitSoon() { refits=0;refitAt=GetTickCount64(); }
    quint64 generation=0;
    long disconnectReason=0,extendedDisconnectReason=0;
    /// Set when the person pressed Disconnect, so that ending is not reported as a problem.
    bool userDisconnect=false;
    /// Some remote computers never say that a sign-in is complete: when this one connected, and
    /// whether it said that the sign-in failed. endedThere: it was ended on purpose, so it is not connected again.
    ULONGLONG connectedAt=0;
    bool signInFailed=false, endedThere=false;
    /// Several screens: whether the control was told it may use them, whether it is asked to, whether
    /// its own fullscreen window is up, and what its connection bar asked of LinXTerm since last read.
    bool multimon=false, allScreens=false, controlFullscreen=false, minimizeAsked=false, screensOwned=false, screensBehind=false;
    // The thread of the control's input window, seen while it is inside the host.
    DWORD inputThread=0;
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id,void** out) override {
        if (!out) return E_POINTER; *out=nullptr;
        if (id==IID_IUnknown || id==IID_IDispatch || id==eventIid()) { *out=static_cast<IDispatch*>(this); AddRef(); return S_OK; }
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ULONG(InterlockedIncrement(&references)); }
    ULONG STDMETHODCALLTYPE Release() override { const auto count=InterlockedDecrement(&references);if(!count)delete this;return ULONG(count); }
    HRESULT STDMETHODCALLTYPE GetTypeInfoCount(UINT* count) override { if (count) *count=0; return S_OK; }
    HRESULT STDMETHODCALLTYPE GetTypeInfo(UINT,LCID,ITypeInfo**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetIDsOfNames(REFIID,LPOLESTR*,UINT,LCID,DISPID*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE Invoke(DISPID id,REFIID,LCID,WORD,DISPPARAMS* args,VARIANT*,EXCEPINFO*,UINT*) override {
        if(closing)return S_OK;
        const long code=args && args->cArgs ? args->rgvarg[0].lVal : 0;
        // OnEnterFullScreenMode and OnLeaveFullScreenMode: the control's own fullscreen window, which
        // covers every screen of this computer and tells the remote computer of each.
        if (id==5) {
            controlFullscreen=true;screensOwned=false;
            // The control goes there by itself while connecting, when it may use several screens: it
            // is sent back at once. Signed in, it goes there when asked, here or with Ctrl+Alt+Break,
            // one tab at a time.
            const HWND other=linxterm_rdp_agent::screens_host();
            if(state!="logged_on" || (other && other!=host)){allScreens=false;leaveSoon();}
            else {allScreens=true;linxterm_rdp_agent::screens_host()=host;}
        }
        if (id==6) {
            controlFullscreen=false;screensOwned=false;
            if(linxterm_rdp_agent::screens_host()==host)linxterm_rdp_agent::screens_host()=nullptr;
            // Back inside LinXTerm's window: the tab's own size is asked for again.
            allScreens=false;targetChanged=0;targetAttempts=0;lastAttempt=0;resizeResult=S_OK;refitSoon();
        }
        // OnRequestContainerMinimize: the minimize button of the control's bar across the screens.
        if (id==14) minimizeAsked=true;
        if (id==4 && controlFullscreen) {allScreens=false;leaveSoon();}
        if (id==1) { state="connecting"; message="Connecting..."; }
        if (id==2) { state="connected"; message="Connected; waiting for the sign-in."; connectedAt=GetTickCount64(); }
        if (id==3) signedIn();
        // OnLogonError: 0 to 2 are a refused account, a password to change and any other refusal; -1, -6
        // and -7 a session that may not be had. The rest only report how the sign-in goes on.
        if (id==22 && ((code>=0 && code<=2) || code==-1 || code==-6 || code==-7)) signInFailed=true;
        if (id==4) {
            forgetChannel();
            state="disconnected";
            message.clear();
            const long extended=getNumber(control,L"ExtendedDisconnectReason");
            disconnectReason=code;extendedDisconnectReason=extended;
            endedThere=!userDisconnect && code!=1 && (code==2 || extended==2 || extended==3 || extended==5 || extended==11 || extended==12);
            // Ending normally is said in plain words: the control describes some of these as "An
            // internal error has occurred". Reasons: 1 this computer, 2 the remote user, 3 the server;
            // extended: 2 and 12 signed out, 3 idle, 4 sign-in too slow, 5 replaced, 11 disconnected there.
            if (userDisconnect || code==1) message=QStringLiteral("Disconnected.");
            else if (extended==2 || extended==12) message=QStringLiteral("You signed out of the remote computer.");
            else if (extended==11 || (code==2 && extended==0)) message=QStringLiteral("The session was disconnected from the remote computer; it is still signed in there.");
            else if (extended==3) message=QStringLiteral("The remote computer disconnected the idle session.");
            else if (extended==4) message=QStringLiteral("Signing in took too long, so the remote computer disconnected.");
            else if (extended==5) message=QStringLiteral("Another connection took over this session.");
            else if (code==3 && extended==0) message=QStringLiteral("The remote computer ended the session.");
            else if (code==4 && extended==0) message=QStringLiteral("The remote computer closed the connection without saying why. (reason 4)");
            else if (code==2055) message=QStringLiteral("The remote computer rejected the username or password.");
            else {
                VARIANT parameters[2]={number(extended),number(code)}, description; VariantInit(&description);
                if (SUCCEEDED(invoke(control,L"GetErrorDescription",DISPATCH_METHOD,parameters,2,&description)) && description.vt==VT_BSTR)
                    message=QString::fromWCharArray(description.bstrVal).trimmed();
                VariantClear(&description);
                if(message.isEmpty())message=QStringLiteral("RDP disconnected.");
                message+=QStringLiteral(" (reason %1, extended %2)").arg(code).arg(extended);
            }
            message+=QStringLiteral(" Use Reconnect to connect again.");
            userDisconnect=false;
        }
        if (id==10) { state="error"; message=QStringLiteral("RDP fatal error %1.").arg(code); }
        if (id==11) message=QStringLiteral("RDP warning %1.").arg(code);
        if (id==12 && args && args->cArgs==2) {remoteSize=QSize(args->rgvarg[1].lVal,args->rgvarg[0].lVal);followed=remoteSize==target || remoteSize==sentSize;refitSoon();}
        // OnConfirmClose is an in/out VARIANT_BOOL*. Never veto a user-requested close.
        if (id==15 && args && args->cArgs && args->rgvarg[0].vt==(VT_BOOL|VT_BYREF)) *args->rgvarg[0].pboolVal=VARIANT_TRUE;
        return S_OK;
    }
    void signedIn() {
        state="logged_on"; message="Remote desktop connected."; sentSize={};lastAttempt=0;
        if(controlFullscreen && !allScreens)leaveSoon();
        // A reconnect that gets the size it asked for may never report a size change, so the
        // size agreed at connection stands until one arrives. Without it the tab kept asking for
        // a resize, which the control refuses with 0x8000ffff.
        if (!remoteSize.isValid()) {
            const QSize agreed(int(getNumber(control,L"DesktopWidth")),int(getNumber(control,L"DesktopHeight")));
            if (agreed.width()>0 && agreed.height()>0) remoteSize=agreed;
        }
    }
    /// A remote computer that never reports the sign-in, as xrdp and other servers do not, left the tab waiting for
    /// ever: its password was not saved, and all screens, resizing and reconnecting stayed off. Up for this
    /// long without a refusal, it counts as signed in.
    void settleSignIn() {
        if(state=="connected" && !signInFailed && connectedAt && GetTickCount64()-connectedAt>=SIGN_IN_SETTLES_MS && getNumber(control,L"Connected")==1)signedIn();
    }
    static constexpr ULONGLONG SIGN_IN_SETTLES_MS=8000;
    /// Leaves the control's own fullscreen once this event has returned.
    void leaveSoon() {
        AddRef();
        QTimer::singleShot(0,QCoreApplication::instance(),[this]{
            if(!closing && control && controlFullscreen && !allScreens)put(control,L"FullScreen",boolVariant(false));
            Release();
        });
    }
    void forgetChannel() {
        if(!channelTab.isEmpty())linxterm_rdp_channel_forget(channelTab.constData());
        channelTab.clear();
    }
    void shutdown() {
        if(closing)return;
        closing=true;
        forgetChannel();
        if (point) { point->Unadvise(cookie); point->Release(); point=nullptr; }
        if (control) { invoke(control,L"Disconnect",DISPATCH_METHOD); control->Release(); control=nullptr; }
        if (host) DestroyWindow(host);
        if (container) container->Release();
        container=nullptr;host=nullptr;
        sharedDrive.release();
        helperDrive.release();
    }
    ~Session() { shutdown(); }
};
struct SessionRelease {void operator()(Session* value) const {if(value){value->shutdown();value->Release();}}};
using OwnedSession=std::unique_ptr<Session,SessionRelease>;
inline std::map<QString,OwnedSession>& sessions() { static std::map<QString,OwnedSession> value; return value; }
inline bool sink_lifetime_probe() {
    OwnedSession value(new Session);auto* retained=value.get();retained->AddRef();value.reset();
    if(!retained->closing)return false;
    const auto outcome=retained->Invoke(4,IID_NULL,0,0,nullptr,nullptr,nullptr,nullptr);
    return SUCCEEDED(outcome) && retained->Release()==0;
}
// Whether the keyboard is in an RDP host, a window inside it, or the control's input window after it has
// left the host. On a dropped connection the control moves that window out, hidden, onto
// a thread of its own, and the keyboard goes with it. The control's thread, remembered from when its window
// was inside the host, is where the focus can then be read.
inline HWND rdp_focus_inside(HWND host, DWORD& inputThread) {
    if(!host)return nullptr;
    struct Search {HWND host;DWORD* thread;HWND found;} search{host,&inputThread,nullptr};
    EnumChildWindows(host,[](HWND child,LPARAM data)->BOOL{
        auto* search=reinterpret_cast<Search*>(data);
        const DWORD thread=GetWindowThreadProcessId(child,nullptr);
        if(thread!=GetCurrentThreadId())*search->thread=thread;
        return TRUE;
    },reinterpret_cast<LPARAM>(&search));
    const DWORD threads[]={GetCurrentThreadId(),inputThread,GetWindowThreadProcessId(GetForegroundWindow(),nullptr)};
    for(const DWORD thread:threads) {
        if(!thread)continue;
        GUITHREADINFO info{};info.cbSize=sizeof(info);
        if(!GetGUIThreadInfo(thread,&info) || !info.hwndFocus)continue;
        const HWND focus=info.hwndFocus;
        if(focus==host || IsChild(host,focus))return focus;
        DWORD process=0;const DWORD owner=GetWindowThreadProcessId(focus,&process);
        // Seen on Windows 11: after a drop the input window is on yet another of the control's threads.
        if(process==GetCurrentProcessId() && owner!=GetCurrentThreadId() && !IsWindowVisible(focus))return focus;
    }
    return nullptr;
}
// Gives the keyboard to LinXTerm's window, joining the control's thread's input for the moment if the
// focus is held there.
inline void rdp_take_focus(HWND window, HWND from) {
    SetFocus(window);
    GUITHREADINFO info{};info.cbSize=sizeof(info);
    const DWORD thread=GetWindowThreadProcessId(from,nullptr);
    if(thread && thread!=GetCurrentThreadId() && GetGUIThreadInfo(thread,&info) && info.hwndFocus==from) {
        if(AttachThreadInput(GetCurrentThreadId(),thread,TRUE)){SetFocus(window);AttachThreadInput(GetCurrentThreadId(),thread,FALSE);}
    }
}
inline QString create(const QString& id,const QJsonObject& options) {
    auto* window=linxterm_window(); if (!window) return "LinXTerm's window is unavailable.";
    static const HRESULT initialized=OleInitialize(nullptr);
    static const PVOID traced=qEnvironmentVariableIsSet("LINXTERM_CRASH_TRACE")?AddVectoredExceptionHandler(1,crashTrace):nullptr;
    Q_UNUSED(traced);
    if (FAILED(initialized)) return failure(initialized);
    // Also cover application quit paths that do not deliver a QML window-close event.
    static const auto cleanup=QObject::connect(QCoreApplication::instance(), &QCoreApplication::aboutToQuit,
        QCoreApplication::instance(), [] { sessions().clear(); });
    Q_UNUSED(cleanup);
    static HMODULE atl=LoadLibraryExW(L"atl.dll",nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    using Init=BOOL (WINAPI*)();
    using Create=HRESULT (WINAPI*)(LPCOLESTR,HWND,IStream*,IUnknown**,IUnknown**,REFIID,IUnknown*);
    const auto init=atl?reinterpret_cast<Init>(GetProcAddress(atl,"AtlAxWinInit")):nullptr;
    const auto createControl=atl?reinterpret_cast<Create>(GetProcAddress(atl,"AtlAxCreateControlEx")):nullptr;
    if (!init || !createControl || !init()) return "Windows ActiveX hosting is unavailable.";
    OwnedSession value(new Session);
    value->host=CreateWindowExW(0,L"STATIC",L"",WS_CHILD|WS_CLIPCHILDREN|WS_CLIPSIBLINGS,0,0,800,600,
        reinterpret_cast<HWND>(window->winId()),nullptr,GetModuleHandleW(nullptr),nullptr);
    if (!value->host) return "Cannot create the embedded RDP viewport.";
    IUnknown* unknown=nullptr;
    auto hr=createControl(L"{8B918B82-7985-4C24-89DF-C33AD2BBFBCD}",value->host,nullptr,&value->container,&unknown,IID_NULL,nullptr);
    if (FAILED(hr)) return failure(hr);
    hr=unknown->QueryInterface(IID_IDispatch,reinterpret_cast<void**>(&value->control)); unknown->Release();
    if (FAILED(hr)) return failure(hr);
    IConnectionPointContainer* points=nullptr;
    hr=value->control->QueryInterface(IID_IConnectionPointContainer,reinterpret_cast<void**>(&points));
    if (SUCCEEDED(hr)) { hr=points->FindConnectionPoint(eventIid(),&value->point); points->Release(); }
    if (SUCCEEDED(hr)) hr=value->point->Advise(static_cast<IDispatch*>(value.get()),&value->cookie);
    if (FAILED(hr)) return failure(hr);
    // Check all security-critical properties. Never downgrade NLA or certificate checks.
    auto* advanced=child(value->control,L"AdvancedSettings9");
    if (!advanced) return "This Windows RDP control lacks the required security settings.";
    const auto settings=options.value("settings").toObject();
    // Windows' own RDP control has no proxy setting: LinXTerm relays a proxy through a port on this
    // computer and gives the control that address instead, so a proxy reaching here was not relayed.
    if (!settings.value("proxy").toObject().isEmpty()) { advanced->Release(); return QStringLiteral("This session goes through a proxy that LinXTerm could not relay."); }
    const auto more=settings.value("options").toObject();
    value->domain=settings.value("domain").toString();
    value->sharedFolder=settings.value("shared_folder").toString();
    value->fileHelper=settings.value("file_helper").toBool();
    value->remoteScale=settings.value("remote_scale").toInt(0);
    value->keyboardLayout=settings.value("keyboard_layout").toString();
    hr=put(value->control,L"Server",string(options.value("host").toString()));
    if (SUCCEEDED(hr)) hr=setAccount(value->control,settings.value("username").toString(),value->domain);
    if (SUCCEEDED(hr)) hr=put(advanced,L"RDPPort",number(options.value("port").toInt(3389)));
    if (SUCCEEDED(hr)) hr=put(advanced,L"EnableCredSspSupport",boolVariant(true));
    // 2 warns when the certificate cannot be checked; 1 does not connect then.
    if (SUCCEEDED(hr)) hr=put(advanced,L"AuthenticationLevel",number(more.value("server_check").toString()==QLatin1String("refuse")?1:2));
    if (SUCCEEDED(hr)) hr=put(advanced,L"RedirectClipboard",boolVariant(settings.value("clipboard").toBool(true)));
    // Keep local devices private unless the session chooses them: every drive and the ports only then.
    const auto devices=settings.value("devices").toObject();
    value->allDrives=devices.value("drives").toBool(false);
    if (SUCCEEDED(hr)) hr=put(advanced,L"RedirectDrives",boolVariant(value->allDrives));
    if (SUCCEEDED(hr)) hr=put(advanced,L"RedirectPrinters",boolVariant(devices.value("printers").toBool(false)));
    if (SUCCEEDED(hr)) hr=put(advanced,L"RedirectPorts",boolVariant(devices.value("ports").toBool(false)));
    if (SUCCEEDED(hr)) hr=put(advanced,L"RedirectSmartCards",boolVariant(devices.value("smart_cards").toBool(false)));
    // Sound: 0 plays it here, 1 leaves it on the remote computer, 2 plays none. The microphone is
    // offered only when chosen.
    if (SUCCEEDED(hr)) hr=put(advanced,L"AudioCaptureRedirectionMode",boolVariant(devices.value("microphone").toBool(false)));
    if (SUCCEEDED(hr)) {
        const QString audio=devices.value("audio").toString(QStringLiteral("local"));
        if(auto* secured=child(value->control,L"SecuredSettings3")) {
            hr=put(secured,L"AudioRedirectionMode",number(audio==QLatin1String("remote")?1:audio==QLatin1String("off")?2:0));
            secured->Release();
        }
    }
    CredentialInterface credentials(value->control);
    if(SUCCEEDED(hr)){
        hr=credentials.disablePrompts();
        if(FAILED(hr)){advanced->Release();return QStringLiteral("Windows RDP credential setup (%1): %2").arg(credentials.operation,failure(hr));}
    }
    value->credentialPromptsDisabled=SUCCEEDED(hr);
    // Told before connecting, so that the control's own fullscreen may later cover every screen.
    // A fixed size (no dynamic resolution) keeps to one screen unless the session asks for every
    // screen: told to use them all, the control lays the desktop out over them when connecting and
    // passes over the size.
    const bool screens=settings.value("dynamic_resolution").toBool(true) || settings.value("all_screens").toBool();
    if(SUCCEEDED(hr)){auto yes=boolVariant(screens);value->multimon=SUCCEEDED(credentials.call(L"UseMultimon",DISPATCH_PROPERTYPUT,&yes)) && screens;}
    put(advanced,L"SmartSizing",boolVariant(true));
    // The shared session scheduler owns retry delay, limits and Stop.
    const auto retryPolicy=put(advanced,L"EnableAutoReconnect",boolVariant(false));
    VARIANT retryValue,retryBool;VariantInit(&retryValue);VariantInit(&retryBool);
    const auto retryRead=invoke(advanced,L"EnableAutoReconnect",DISPATCH_PROPERTYGET,nullptr,0,&retryValue);
    const bool retryDisabled=SUCCEEDED(retryPolicy) && SUCCEEDED(retryRead)
        && SUCCEEDED(VariantChangeType(&retryBool,&retryValue,0,VT_BOOL)) && retryBool.boolVal==VARIANT_FALSE;
    VariantClear(&retryBool);VariantClear(&retryValue);
    if(!retryDisabled) {
        advanced->Release();return "Cannot disable the native RDP automatic retry loop.";
    }
    // The file helper's channel comes from this program's own VirtualChannelEntry.
    if(value->fileHelper && FAILED(put(advanced,L"PluginDlls",string(QDir::toNativeSeparators(QCoreApplication::applicationFilePath()))))) {
        advanced->Release();return "This Windows RDP control cannot load LinXTerm's file channel.";
    }
    // A chosen keyboard layout; without one the control tells the server this computer's.
    if(!value->keyboardLayout.isEmpty() && FAILED(put(advanced,L"KeyBoardLayoutStr",string(value->keyboardLayout)))) {
        advanced->Release();return "This Windows RDP control cannot set the keyboard layout.";
    }
    put(advanced,L"allowBackgroundInput",number(1));
    // The console session, the desktop experience, a start program, where Windows key
    // combinations go, and a Remote Desktop Gateway. Each one asked for must be taken.
    QString refused;
    if(more.value("admin_console").toBool() && FAILED(put(advanced,L"ConnectToAdministerServer",boolVariant(true))))refused=QStringLiteral("connecting to the console session");
    // Never desktop composition (0x100) here: with it, this control made LinXTerm crash on quitting.
    if(refused.isEmpty() && FAILED(put(advanced,L"PerformanceFlags",number(options.value("performance_flags").toInt(0x80) & ~0x100))))refused=QStringLiteral("the desktop experience");
    if(refused.isEmpty()) {
        const QString program=more.value("start_program").toString(),folder=more.value("start_folder").toString(),keys=more.value("key_combinations").toString(QStringLiteral("fullscreen"));
        // Only what the session changes is set: the control's own defaults are full screen and no program.
        if(program.isEmpty() && keys==QLatin1String("fullscreen")) {}
        else if(auto* secured=child(value->control,L"SecuredSettings3")) {
            if(!program.isEmpty() && (FAILED(put(secured,L"StartProgram",string(program))) || (!folder.isEmpty() && FAILED(put(secured,L"WorkDir",string(folder))))))refused=QStringLiteral("the start program");
            if(refused.isEmpty() && keys!=QLatin1String("fullscreen") && FAILED(put(secured,L"KeyboardHookMode",number(keys==QLatin1String("local")?0:keys==QLatin1String("remote")?1:2))))refused=QStringLiteral("where Windows key combinations go");
            secured->Release();
        } else refused=QStringLiteral("the start program and Windows key combinations");
    }
    const QString gateway=options.value("rd_gateway_host").toString();
    if(refused.isEmpty() && !gateway.isEmpty()) {
        // Always through the gateway, named here, signed in to with the session's own account.
        auto* transport=child(value->control,L"TransportSettings2");
        const int port=options.value("rd_gateway_port").toInt(443);
        const QString address=port==443?gateway:QStringLiteral("%1:%2").arg(gateway).arg(port);
        if(!transport || FAILED(put(transport,L"GatewayHostname",string(address))) || FAILED(put(transport,L"GatewayUsageMethod",number(1)))
           || FAILED(put(transport,L"GatewayProfileUsageMethod",number(1))) || FAILED(put(transport,L"GatewayCredsSource",number(0)))
           || FAILED(put(transport,L"GatewayCredSharing",number(1))))refused=QStringLiteral("the Remote Desktop Gateway");
        if(transport)transport->Release();
    }
    if(!refused.isEmpty()) { advanced->Release(); return QStringLiteral("This Windows RDP control does not take %1.").arg(refused); }
    // The control's own fullscreen, which covers every screen, is chosen before connecting.
    put(advanced,L"ContainerHandledFullScreen",number(value->multimon?0:1));
    // LinXTerm's own bar shows there, as in its fullscreen, in place of the control's.
    put(advanced,L"DisplayConnectionBar",boolVariant(false));
    advanced->Release();
    if (FAILED(hr)) return failure(hr);
    put(value->control,L"DesktopWidth",number(1280)); put(value->control,L"DesktopHeight",number(720));
    const int depth=more.value("colour_depth").toInt(32);
    if(FAILED(put(value->control,L"ColorDepth",number(depth))))return QStringLiteral("This Windows RDP control does not take a colour depth of %1 bits.").arg(depth);
    value->dynamic=settings.value("dynamic_resolution").toBool(true);
    const auto size=more.value("resolution").toArray();
    if(size.size()==2)value->fixedSize=QSize(size.at(0).toInt(),size.at(1).toInt());
    sessions()[id]=std::move(value); return {};
}
}
#endif

inline QString native_rdp_action(const QString& command,const QString& payload,const QString& password) {
    QJsonObject result;
#ifdef Q_OS_WIN
    using namespace linxterm_rdp;
    if(command=="lifetime_probe")return QString::fromUtf8(sink_lifetime_probe()?"{\"ok\":true}":"{\"ok\":false}");
    const auto options=QJsonDocument::fromJson(payload.toUtf8()).object(); const auto id=options.value("id").toString();
    if (command=="create") {
        const auto error=create(id,options); result["ok"]=error.isEmpty(); result["error"]=error;
    } else if (command=="close_all") { sessions().clear();linxterm_glass::pictures().clear(); result["ok"]=true; }
    else if (command=="close") { sessions().erase(id);linxterm_glass::pictures().remove(id); result["ok"]=true; }
    else {
        const auto found=sessions().find(id);
        if (found==sessions().end()) { result["ok"]=false; result["error"]="RDP tab is no longer open."; }
        // Being closed: its control is released, so nothing more is asked of it (the status tick
        // asked a released control for its screens while LinXTerm quit, and crashed with 0xc000041d).
        else if (found->second->closing || !found->second->control) { result["ok"]=false; result["error"]="RDP tab is closing."; result["state"]="disconnected"; }
        else {
            auto& value=*found->second; HRESULT hr=S_OK;
            value.settleSignIn();
            if(command=="agent_capture") {
                if(value.state!="logged_on") {hr=E_ACCESSDENIED;}
                else result=rdp_agent_image(linxterm_rdp_agent::capture(value.control,value.host),options);
                if(result.value("ok")==false)hr=E_FAIL;
            }else if(command=="agent_resize") {
                const int asked=options.value("width").toInt(),high=options.value("height").toInt();
                value.agentSize=asked>0 && high>0?QSize(asked,high):QSize();
                value.targetChanged=0;value.targetAttempts=0;value.lastAttempt=0;value.resizeResult=S_OK;
            }else if(command=="agent_input") {
                if(value.state!="logged_on" || options.value("expected_generation").toDouble()!=double(value.generation) || (options.value("expected_width").toInt()>0 && (options.value("expected_width").toInt()!=value.remoteSize.width() || options.value("expected_height").toInt()!=value.remoteSize.height())))hr=E_ACCESSDENIED;
                else hr=linxterm_rdp_agent::input(value.control,value.host,options.value("events").toArray(),options.value("validate_only").toBool());
            }else if (command=="connect") {
                QString problem;
                if (getNumber(value.control,L"Connected")!=0) hr=E_UNEXPECTED;
                else {
                    ++value.generation;
                    value.sentSize={};value.remoteSize={};value.followed=false;value.resizeAttempts=0;value.targetAttempts=0;value.lastAttempt=0;value.resizeResult=S_OK;
                    value.disconnectReason=0;value.extendedDisconnectReason=0;value.userDisconnect=false;
                    value.connectedAt=0;value.signInFailed=false;value.endedThere=false;
                    // Negotiate the actual tab size before connecting, including reconnects; without
                    // dynamic resolution, the fixed size the session chose, or the tab's.
                    const QSize size=!value.dynamic && value.fixedSize.isValid()?value.fixedSize:value.target;
                    put(value.control,L"DesktopWidth",number(size.width()));
                    put(value.control,L"DesktopHeight",number(size.height()));
                    // An SSH gateway's port on this computer, ready only now.
                    const auto route=options.value("route").toObject();
                    if(!route.isEmpty()) {
                        hr=put(value.control,L"Server",string(route.value("host").toString()));
                        if(auto* advanced=child(value.control,L"AdvancedSettings9")) {
                            if(SUCCEEDED(hr))hr=put(advanced,L"RDPPort",number(route.value("port").toInt()));
                            advanced->Release();
                        } else hr=E_NOINTERFACE;
                    }
                    if(SUCCEEDED(hr))hr=setAccount(value.control,options.value("username").toString(),value.domain);
                    // The remote desktop's scale: chosen, or this display's, in quarters. Windows takes
                    // a device scale of 100, 140 or 180 beside it.
                    if(SUCCEEDED(hr)) {
                        auto* main=linxterm_window_named(QStringLiteral("LinXTermMainWindow"));
                        const int automatic=qRound((main?main->devicePixelRatio():1.0)*4)*25;
                        value.desktopScale=std::clamp(value.remoteScale>0?value.remoteScale:automatic,100,500);
                        value.deviceScale=value.desktopScale<125?100:value.desktopScale<175?140:180;
                        hr=linxterm_rdp_scale(value.control,value.desktopScale,value.deviceScale);
                    }
                    const auto helperFolder=options.value("helper_folder").toString();
                    if(SUCCEEDED(hr) && (!value.sharedFolder.isEmpty() || !helperFolder.isEmpty())) {
                        QStringList drives;
                        if(!value.sharedFolder.isEmpty()) {problem=value.sharedDrive.map(value.sharedFolder);drives<<value.sharedDrive.name();}
                        if(problem.isEmpty() && !helperFolder.isEmpty()) {
                            // Each connection gets a fresh copy of the helper, so its letter does too.
                            value.helperDrive.release();
                            problem=value.helperDrive.map(helperFolder);drives<<value.helperDrive.name();
                        }
                        if(problem.isEmpty())problem=shareOnly(value.control,drives,value.allDrives);
                        if(problem.isEmpty()){result["shared_drive"]=value.sharedDrive.name();result["helper_drive"]=value.helperDrive.name();}
                        else {value.sharedDrive.release();value.helperDrive.release();hr=E_FAIL;}
                    }
                    if(SUCCEEDED(hr)) {
                    CredentialInterface credentials(value.control);
                    if(SUCCEEDED(hr))hr=credentials.disablePrompts();
                    value.credentialPromptsDisabled=SUCCEEDED(hr);
                    if(SUCCEEDED(hr))hr=credentials.setPassword(password);
                    if (SUCCEEDED(hr) && value.fileHelper) {value.channelTab=id.toUtf8();linxterm_rdp_channel_expect(value.channelTab.constData());}
                    if (SUCCEEDED(hr)) { result["connect_invoked"]=true;hr=invoke(value.control,L"Connect",DISPATCH_METHOD); }
                    if (FAILED(hr)) value.forgetChannel();
                    if (SUCCEEDED(hr)) { value.state="connecting"; value.message=value.sharedDrive.letter?QStringLiteral("Connecting, sharing %1 as %2...").arg(QDir::toNativeSeparators(value.sharedFolder),value.sharedDrive.name()):QStringLiteral("Connecting..."); }
                    }
                }
                if(FAILED(hr)){value.state="error";value.message=problem.isEmpty()?failure(hr):problem;}
            } else if (command=="disconnect") {
                value.userDisconnect=true;
                if (getNumber(value.control,L"Connected")) hr=invoke(value.control,L"Disconnect",DISPATCH_METHOD);
                else { value.state="disconnected"; value.message="Disconnected."; }
            } else if (command=="screens") {
                // Every screen: the control's own fullscreen window, which lays the remote desktop out
                // over this computer's screens. One screen: back inside LinXTerm's window.
                const bool all=options.value("all").toBool();
                const HWND other=linxterm_rdp_agent::screens_host();
                QString refusal;
                if(!value.multimon)refusal=QStringLiteral("This Windows RDP control cannot use several screens.");
                else if(all && value.state!="logged_on")refusal=QStringLiteral("Connect and sign in first.");
                else if(all && other && other!=value.host)refusal=QStringLiteral("Another remote desktop is on every screen. Return it to one screen first.");
                else if(all && GetSystemMetrics(SM_CMONITORS)<2)refusal=QStringLiteral("This computer has one screen.");
                if(!refusal.isEmpty()){result["ok"]=false;result["error"]=refusal;hr=E_ABORT;}
                else if(all) {value.allScreens=true;hr=put(value.control,L"FullScreen",boolVariant(true));if(FAILED(hr))value.allScreens=false;}
                else {value.allScreens=false;if(value.controlFullscreen)hr=put(value.control,L"FullScreen",boolVariant(false));}
            } else if (command=="refresh") {
                // Windows' control redraws on its own; asking it to is harmless.
                if(value.host)InvalidateRect(value.host,nullptr,TRUE);
            } else if (command=="fit") {
                value.fit=options.value("fit").toBool(true); auto* advanced=child(value.control,L"AdvancedSettings9");
                hr=put(advanced,L"SmartSizing",boolVariant(value.fit)); if (advanced) advanced->Release();
            } else if (command=="viewport") {
                auto* window=linxterm_window_named(options.value("window").toString(QStringLiteral("LinXTermMainWindow"))); const qreal scale=window?window->devicePixelRatio():1;
                if(window && GetParent(value.host)!=reinterpret_cast<HWND>(window->winId())) {
                    ShowWindow(value.host,SW_HIDE);
                    SetParent(value.host,reinterpret_cast<HWND>(window->winId()));
                }
                int width=qRound(options.value("width").toDouble()*scale),height=qRound(options.value("height").toDouble()*scale);
                int left=qRound(options.value("x").toDouble()*scale),top=qRound(options.value("y").toDouble()*scale);
                const bool show=options.value("visible").toBool() && width>0 && height>0;
                const auto tabSize=rdp_display_size(width,height);
                if(value.remoteSize.isValid() && value.remoteSize==value.target && value.connectedAt && GetTickCount64()-value.connectedAt>=1500)value.followed=true;
                // A desktop with a size of its own, larger than the tab: the control shrinks it to its window, each
                // way by itself, which squashes it. So its window takes the desktop's shape, in the middle of the tab.
                // Smaller than the tab, the control shows it as it is, in the middle.
                const QRect place=value.fit && !value.allScreens && value.keepsSize()?rdp_place_in(value.remoteSize,QSize(width,height)):QRect(0,0,width,height);
                if(show)result["place"]=QJsonArray{place.x()/double(width),place.y()/double(height),place.width()/double(width),place.height()/double(height)};
                left+=place.x();top+=place.y();width=place.width();height=place.height();
                RECT was{};GetClientRect(value.host,&was);
                if(std::abs(was.right-width)>1 || was.bottom!=height)value.refitSoon();
                int narrower=0;
                if(show && value.fit && !value.allScreens && value.refits<3 && GetTickCount64()-value.refitAt>=600 && (value.state=="connected" || value.state=="logged_on")) {
                    const QSize picture=linxterm_rdp_agent::picture_size(value.host);
                    if(picture.width()>width+8 || picture.height()>height+8){narrower=1;++value.refits;value.refitAt=GetTickCount64();}
                }
                SetWindowPos(value.host,nullptr,left,top,width-narrower,height,SWP_NOACTIVATE|SWP_NOZORDER);
                // An ended session's control is a blank white window: hidden, the tab shows why it ended.
                const bool ended=value.state=="disconnected" || value.state=="error";
                // A menu or dialog is drawn by LinXTerm, underneath this window, so it shows through
                // holes cut for it: the desktop stays on screen and keeps updating. It takes no
                // input meanwhile, which also lets a click on it reach LinXTerm and close a menu.
                value.overlaid=options.value("overlaid").toBool();
                // A tooltip has a hole too, though it leaves the desktop taking input.
                QVector<NativeHole> holes;
                if(show && !ended) for(const auto& entry:options.value("holes").toArray())
                    holes.append(native_hole(entry.toObject(),scale,left,top));
                const auto glass=linxterm_glass::behind(id,value.host,value.holes,0,holes,show && !ended && options.value("glass").toBool(),native_clear(options),
                    [&]{return linxterm_rdp_agent::capture(value.control,value.host);});
                result["picture"]=glass.picture;result["picture_again"]=glass.again;
                if(holes!=value.holes && !glass.hold) {
                    value.holes=holes;
                    native_cut(value.host,holes);
                }
                // The keyboard leaves the desktop whenever it cannot take input: under a dialog or menu, hidden,
                // or ended. After a dropped connection the control's input window kept it, so a
                // sign-in opened by a click on Reconnect showed its password field but took no keys. That
                // window can belong to the control's own thread, where GetFocus on this one does not see it.
                if(window && !value.allScreens && (value.overlaid || !show || ended))if(const HWND held=rdp_focus_inside(value.host,value.inputThread))rdp_take_focus(reinterpret_cast<HWND>(window->winId()),held);
                if(bool(IsWindowEnabled(value.host))==value.overlaid) {
                    if(value.overlaid && window && IsChild(value.host,GetFocus()))SetFocus(reinterpret_cast<HWND>(window->winId()));
                    EnableWindow(value.host,!value.overlaid);
                }
                ShowWindow(value.host,show && !ended?SW_SHOWNA:SW_HIDE);
                // An agent's size holds until it asks to follow the tab again, and never exceeds the tab.
                const auto wanted=value.agentSize.isValid()?rdp_display_size(qMin(value.agentSize.width(),tabSize.width()),qMin(value.agentSize.height(),tabSize.height())):tabSize;const auto now=GetTickCount64();
                if(value.minimizeAsked){result["minimize_asked"]=true;value.minimizeAsked=false;}
                if(value.allScreens && value.controlFullscreen) {
                    const bool minimized=window && IsIconic(reinterpret_cast<HWND>(window->winId()));
                    // A dialog or menu of LinXTerm's, another tab chosen, or the tab gone to another
                    // window: all would sit unseen behind the desktop, so it returns to one screen.
                    if(!minimized && (!options.value("visible").toBool() || options.value("overlaid").toBool())) {value.allScreens=false;put(value.control,L"FullScreen",boolVariant(false));}
                    else if(const auto inner=linxterm_rdp_agent::screens_window()) {
                        // The control's window belongs to LinXTerm's: one taskbar button, minimized and
                        // brought back together, and in front again when it returns.
                        const auto top=GetAncestor(inner,GA_ROOT);
                        if(!value.screensOwned && window) {
                            // Hidden while its owner is set, so that the taskbar drops its button.
                            ShowWindow(top,SW_HIDE);SetWindowLongPtrW(top,GWLP_HWNDPARENT,LONG_PTR(window->winId()));ShowWindow(top,SW_SHOW);
                            SetForegroundWindow(top);SetFocus(inner);value.screensOwned=true;
                        }
                        // Hosted in another program, the control makes this window the size of one screen
                        // while the desktop inside it is the size of them all: it is laid over every
                        // screen here, from the top left corner of the leftmost and highest.
                        RECT place{},whole{};
                        if(!minimized && IsWindowVisible(top) && GetWindowRect(top,&place) && GetClientRect(inner,&whole)) {
                            const int left=GetSystemMetrics(SM_XVIRTUALSCREEN),high=GetSystemMetrics(SM_YVIRTUALSCREEN);
                            if(whole.right>0 && whole.bottom>0 && (place.left!=left || place.top!=high || place.right-place.left!=whole.right || place.bottom-place.top!=whole.bottom))
                                SetWindowPos(top,nullptr,left,high,whole.right,whole.bottom,SWP_NOZORDER|SWP_NOACTIVATE);
                        }
                        if(value.screensBehind && !minimized && IsWindowVisible(top)){SetForegroundWindow(top);SetFocus(inner);}
                        value.screensBehind=minimized;
                    }
                }
                // While a macro plays on the tab, its bar above the desktop takes a little room: the
                // desktop keeps its size meanwhile, and the picture is fitted.
                const bool hold=options.value("hold_size").toBool();
                if(show && !value.overlaid && !value.allScreens && !hold && wanted!=value.target) { value.target=wanted;value.targetChanged=now;value.targetAttempts=0;value.resizeResult=S_OK; }
                if (show && !value.overlaid && !value.allScreens && !hold && value.dynamic && value.state=="logged_on" && now-value.targetChanged>=250 &&
                    // A session still signing in, such as one setting up a shared drive, may ignore early
                    // requests: wait longer between the tries.
                    wanted!=value.remoteSize && value.targetAttempts<RDP_RESIZE_TRIES && now-value.lastAttempt>=ULONGLONG(std::max(1000,rdp_resize_wait_ms(value.targetAttempts)))) {
                    // Use real physical dimensions; zero dimensions are rejected by some controls.
                    VARIANT args[7]={number(value.deviceScale),number(value.desktopScale),number(0),number(rdp_physical_mm(wanted.height())),number(rdp_physical_mm(wanted.width())),number(wanted.height()),number(wanted.width())};
                    value.resizeResult=invoke(value.control,L"UpdateSessionDisplaySettings",DISPATCH_METHOD,args,7);
                    value.lastAttempt=now;++value.resizeAttempts;++value.targetAttempts;
                    if(SUCCEEDED(value.resizeResult)) value.sentSize=wanted;
                }
                result["embedded"]=window && GetParent(value.host)==reinterpret_cast<HWND>(window->winId());
                result["native_shown"]=bool(IsWindowVisible(value.host)); result["holes"]=value.holes.size(); result["width"]=width; result["height"]=height;
                result["viewport_y"]=top;
            }
            const auto surface=linxterm_rdp_agent::surface_size(value.host);
            if(!result.contains("surface_width")){result["surface_width"]=surface.width();result["surface_height"]=surface.height();}result["visible"]=linxterm_rdp_agent::available(value.host) && !value.overlaid;result["generation"]=double(value.generation);result["file_helper"]=value.fileHelper;result["helper_drive"]=value.helperDrive.name();
            result["connection"]=int(getNumber(value.control,L"Connected"));
            result["multi_screen"]=value.multimon;result["all_screens"]=value.allScreens;result["screens"]=int(GetSystemMetrics(SM_CMONITORS));
            if(command=="screens" || command=="status") {
                CredentialInterface more(value.control);VARIANT count;VariantInit(&count);
                if(SUCCEEDED(more.call(L"RemoteMonitorCount",DISPATCH_PROPERTYGET,nullptr,&count)) && SUCCEEDED(VariantChangeType(&count,&count,0,VT_I4)))result["remote_monitors"]=int(count.lVal);
                VariantClear(&count);
                if(const auto inner=value.allScreens?linxterm_rdp_agent::screens_window():nullptr){
                    const auto top=GetAncestor(inner,GA_ROOT);RECT place{};GetWindowRect(top,&place);
                    result["screens_window_shown"]=bool(IsWindowVisible(top));result["screens_window_owned"]=GetWindow(top,GW_OWNER)!=nullptr;
                    result["screens_window_place"]=QJsonArray{int(place.left),int(place.top),int(place.right-place.left),int(place.bottom-place.top)};
                    result["screens_place"]=QJsonArray{GetSystemMetrics(SM_XVIRTUALSCREEN),GetSystemMetrics(SM_YVIRTUALSCREEN),GetSystemMetrics(SM_CXVIRTUALSCREEN),GetSystemMetrics(SM_CYVIRTUALSCREEN)};
                }
            }
            result["credential_prompts_disabled"]=value.credentialPromptsDisabled;result["ended_there"]=value.endedThere;
            result["disconnect_reason"]=double(value.disconnectReason);result["extended_disconnect_reason"]=double(value.extendedDisconnectReason);
            result["frame_width"]=value.remoteSize.width();result["frame_height"]=value.remoteSize.height();
            result["target_width"]=value.target.width();result["target_height"]=value.target.height();
            result["dynamic_resolution"]=value.dynamic;result["desktop_scale"]=value.desktopScale;result["device_scale"]=value.deviceScale;result["keyboard_layout"]=value.keyboardLayout;result["resize_attempts"]=value.resizeAttempts;
            result["resize_error"]=FAILED(value.resizeResult)?failure(value.resizeResult):QString();
            result["resize_state"]=!value.dynamic ? "fixed" : value.remoteSize==value.target ? "matched" : FAILED(value.resizeResult) ? "failed" : value.targetAttempts>=RDP_RESIZE_TRIES ? "server_kept_resolution" : "pending";
            // Asked every time and never followed: the remote computer keeps a size of its own.
            result["keeps_size"]=value.dynamic && value.state=="logged_on" && value.remoteSize!=value.target && value.targetAttempts>=RDP_RESIZE_TRIES;
            result["whole_width"]=GetSystemMetrics(SM_CXVIRTUALSCREEN);result["whole_height"]=GetSystemMetrics(SM_CYVIRTUALSCREEN);
            result["refits"]=value.refits;result["fit"]=value.fit; if(!result.contains("ok"))result["ok"]=SUCCEEDED(hr); result["state"]=value.state; result["message"]=value.message;
            if(FAILED(hr) && !result.contains("error"))result["error"]=hr==HRESULT_FROM_WIN32(ERROR_NO_UNICODE_TRANSLATION)?QStringLiteral("Text contains a character unavailable in the Windows RDP keyboard layout. Nothing was typed for this text action."):failure(hr);
        }
    }
#elif defined(LINXTERM_FREERDP)
    return linux_rdp_action(command,payload,password);
#else
    Q_UNUSED(command); Q_UNUSED(payload); Q_UNUSED(password);
    result["ok"]=false; result["error"]="The Windows RDP control is unavailable on this platform.";
#endif
    return QString::fromUtf8(QJsonDocument(result).toJson(QJsonDocument::Compact));
}
#endif
