// Optional Windbar XAML diagnostics client. All changes are scoped to TaskbarFrame.
#define NOMINMAX
#include <windows.h>
#undef GetCurrentTime
#include <ocidl.h>
#include <xamlom.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.UI.Xaml.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <winrt/Windows.UI.Xaml.Input.h>
#include <winrt/Windows.UI.Xaml.Hosting.h>
#include <winrt/Windows.UI.Composition.h>
#include <winrt/Windows.System.Threading.h>
#include <chrono>
#include <vector>
#include <string_view>

namespace x = winrt::Windows::UI::Xaml;
using namespace std::chrono_literals;
using Element = x::FrameworkElement;
using Tree = x::Media::VisualTreeHelper;
using Host = x::Hosting::ElementCompositionPreview;
using Weak = winrt::weak_ref<Element>;
constexpr GUID clientId{0x0b345036,0xe68c,0x4ab7,{0x81,0xa9,0x4e,0x54,0x51,0xaa,0x32,0xfb}};
constexpr auto settingsKey=L"Windbar.Taskbar.Style.1";
constexpr auto statusKey=L"Windbar.Taskbar.Status.1";

struct Background {
    Weak node;
    double initial;
    bool border;
};
struct Icon {
    Weak button, image;
    winrt::event_token enter{}, exit{};
    winrt::Windows::Foundation::Numerics::float3 center;
};

void animate(Weak const& weak, float scale) noexcept {
    try {
        if (auto icon=weak.get()) {
            auto v=Host::GetElementVisual(icon);
            auto anim=v.Compositor().CreateVector3KeyFrameAnimation();
            anim.InsertKeyFrame(1.f,{scale,scale,1.f});
            anim.Duration(130ms);
            v.StartAnimation(L"Scale",anim);
        }
    } catch (...) {}
}

struct Frame {
    Weak root;
    std::vector<Background> backgrounds;
    std::vector<Icon> icons;
    unsigned current=0;
    bool dirty=true;
    explicit Frame(Element const& frame):root(frame) {}

    void reset() noexcept {
        for(auto& b:backgrounds) try {
            if(auto e=b.node.get()) e.Opacity(b.initial);
        } catch (...) {}
        for(auto& i:icons) try {
            if(auto button=i.button.get()){
                button.PointerEntered(i.enter);
                button.PointerExited(i.exit);
            }
            if(auto image=i.image.get()){
                auto v=Host::GetElementVisual(image);
                v.StopAnimation(L"Scale");
                v.Scale({1.f,1.f,1.f});
                v.CenterPoint(i.center);
            }
        } catch (...) {}
        backgrounds.clear();
        icons.clear();
    }
    void visit(x::DependencyObject const& node, Element button, bool background, int depth=0) {
        if(depth>32) return;
        auto e=node.try_as<Element>();
        if(e) {
            auto type=winrt::get_class_name(e);
            auto name=e.Name();
            if(type==L"Taskbar.TaskbarBackground") background=true;
            if(type==L"Taskbar.TaskListButton" || name==L"TaskListButton") button=e;
            auto alpha=current&255;
            if(alpha && background && (name==L"BackgroundFill" || name==L"BackgroundStroke")){
                auto original=e.Opacity();
                backgrounds.push_back({e,original,name==L"BackgroundStroke"});
                e.Opacity(original*(100-alpha)/100.);
            }
            auto zoom=(current>>8)&255;
            if(zoom && button && name==L"Icon" && e.ActualWidth()>0 && e.ActualWidth()<=64){
                auto v=Host::GetElementVisual(e);
                icons.push_back({button,e,{},{},v.CenterPoint()});
                auto& icon=icons.back();
                v.CenterPoint({float(e.ActualWidth()/2),float(e.ActualHeight()/2),0});
                icon.enter=button.PointerEntered([weak=icon.image,zoom](auto&&,auto&&) noexcept {
                    animate(weak,1.f+zoom/100.f);
                });
                icon.exit=button.PointerExited([weak=icon.image](auto&&,auto&&) noexcept {
                    animate(weak,1.f);
                });
            }
        }
        int count=Tree::GetChildrenCount(node);
        for(int i=0;i<count;++i) visit(Tree::GetChild(node,i),button,background,depth+1);
    }
    void tick(x::DispatcherTimer const& timer) noexcept {
        try {
            auto frame=root.get();
            if(!frame){reset();timer.Stop();return;}
            auto owner=FindWindowW(L"Windbar.Native",L"Windbar Controller");
            unsigned style=owner?unsigned(uintptr_t(GetPropW(owner,settingsKey))):0;
            if((style&255)>100 || (style>>8)>40) style=0;
            if(style!=current || (dirty && style)){
                reset();
                current=style;
                dirty=false;
                if(style) visit(frame,nullptr,false);
            }
            if(owner && style) {
                unsigned status=1;
                for(auto& b:backgrounds) if(!b.border) status|=2;
                if(!icons.empty()) status|=4;
                SetPropW(owner,statusKey,HANDLE(uintptr_t(status)));
            }
        } catch (...) {reset();dirty=true;}
    }
};
thread_local std::vector<std::weak_ptr<Frame>> frames;

struct Watcher : winrt::implements<Watcher,IVisualTreeServiceCallback2> {
    winrt::com_ptr<IXamlDiagnostics> diagnostics;
    explicit Watcher(winrt::com_ptr<IXamlDiagnostics> d):diagnostics(std::move(d)){}
    HRESULT STDMETHODCALLTYPE OnElementStateChanged(InstanceHandle,VisualElementState,LPCWSTR) noexcept override {return S_OK;}
    HRESULT STDMETHODCALLTYPE OnVisualTreeChange(ParentChildRelation,VisualElement el,VisualMutationType mutation) noexcept override {
        try {
            if(mutation!=Add || !el.Type) return S_OK;
            std::wstring_view type(el.Type);
            if(type==L"Taskbar.TaskbarFrame"){
                winrt::Windows::Foundation::IInspectable object{nullptr};
                winrt::check_hresult(diagnostics->GetIInspectableFromHandle(el.Handle,reinterpret_cast<::IInspectable**>(winrt::put_abi(object))));
                auto root=object.as<Element>();
                std::erase_if(frames,[](auto const& f){return f.expired();});
                for(auto const& w:frames) if(auto f=w.lock(); f && f->root.get()==root) return S_OK;
                auto state=std::make_shared<Frame>(root);
                frames.push_back(state);
                x::DispatcherTimer timer;
                timer.Interval(350ms);
                timer.Tick([state](auto const& t,auto&&) noexcept { try {state->tick(t.template as<x::DispatcherTimer>());}catch(...){} });
                timer.Start();
            } else if(type==L"Taskbar.TaskListButton" || (el.Name && (wcscmp(el.Name,L"BackgroundFill")==0 || wcscmp(el.Name,L"Icon")==0))) {
                for(auto const& w:frames) if(auto f=w.lock()) f->dirty=true;
            }
        } catch (...) {}
        return S_OK;
    }
};
struct Client : winrt::implements<Client,IObjectWithSite> {
    winrt::com_ptr<IUnknown> site;
    HRESULT STDMETHODCALLTYPE SetSite(IUnknown* value) noexcept override {
        try {
            site.copy_from(value);
            if(value) {
                auto service=site.as<IVisualTreeService>();
                auto watcher=winrt::make_self<Watcher>(site.as<IXamlDiagnostics>());
                // The initial tree enumeration must not block XAML activation.
                winrt::Windows::System::Threading::ThreadPool::RunAsync([service,watcher](auto&&) noexcept {
                    service->AdviseVisualTreeChange(watcher.get());
                });
            }
            return S_OK;
        }catch(...){return winrt::to_hresult();}
    }
    HRESULT STDMETHODCALLTYPE GetSite(REFIID id,void** out) noexcept override {
        return site?site->QueryInterface(id,out):E_FAIL;
    }
};
struct Factory : winrt::implements<Factory,IClassFactory> {
    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown* outer,REFIID id,void** out) noexcept override {
        if(outer) return CLASS_E_NOAGGREGATION;
        try{return winrt::make_self<Client>()->QueryInterface(id,out);}
        catch(...){return winrt::to_hresult();}
    }
    HRESULT STDMETHODCALLTYPE LockServer(BOOL) noexcept override {return S_OK;}
};
STDAPI DllGetClassObject(REFCLSID cls,REFIID id,void** out) {
    if(cls!=clientId) return CLASS_E_CLASSNOTAVAILABLE;
    try{return winrt::make_self<Factory>()->QueryInterface(id,out);}
    catch(...){return winrt::to_hresult();}
}
STDAPI DllCanUnloadNow() {
    return winrt::get_module_lock()?S_FALSE:S_OK;
}
