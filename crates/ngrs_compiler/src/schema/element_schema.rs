//! Port of `@angular/compiler/src/schema/element_schema_registry.ts` and
//! `@angular/compiler/src/schema/dom_element_schema_registry.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/schema/element_schema_registry.ts`
//! Reference: `_submodules/angular/packages/compiler/src/schema/dom_element_schema_registry.ts`

use std::borrow::Cow;
use std::fmt;
use std::sync::OnceLock;

use rustc_hash::{FxHashMap, FxHashSet};

use super::dom_security::{
    MATH_ML_NAMESPACE, SVG_NAMESPACE, check_security_context, prop_has_any_security_context,
};
use super::security_context::SecurityContext;

const BOOLEAN: &str = "boolean";
const NUMBER: &str = "number";
const STRING: &str = "string";
const OBJECT: &str = "object";

/// Metadata describing an Angular template schema (e.g. `CUSTOM_ELEMENTS_SCHEMA`,
/// `NO_ERRORS_SCHEMA`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SchemaMetadata {
    pub name: Cow<'static, str>,
}

pub const CUSTOM_ELEMENTS_SCHEMA: SchemaMetadata = SchemaMetadata {
    name: Cow::Borrowed("custom-elements"),
};

pub const NO_ERRORS_SCHEMA: SchemaMetadata = SchemaMetadata {
    name: Cow::Borrowed("no-errors-schema"),
};

/// Result of validating a property or attribute name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationResult {
    pub error: bool,
    pub msg: Option<String>,
}

/// Value passed to [`ElementSchemaRegistry::normalize_animation_style_value`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimationStyleInput<'a> {
    Str(&'a str),
    Number(f64),
}

impl<'a> From<&'a str> for AnimationStyleInput<'a> {
    fn from(value: &'a str) -> Self {
        Self::Str(value)
    }
}

impl From<f64> for AnimationStyleInput<'_> {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<i32> for AnimationStyleInput<'_> {
    fn from(value: i32) -> Self {
        Self::Number(f64::from(value))
    }
}

impl fmt::Display for AnimationStyleInput<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Str(s) => f.write_str(s),
            Self::Number(n) => {
                let normalized = if *n == 0.0 { 0.0 } else { *n };
                write!(f, "{normalized}")
            }
        }
    }
}

/// Result of [`ElementSchemaRegistry::normalize_animation_style_value`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationStyleValueResult {
    pub error: Option<String>,
    pub value: String,
}

/// Port of Angular's `ElementSchemaRegistry` abstract class.
pub trait ElementSchemaRegistry {
    fn has_property(
        &self,
        tag_name: &str,
        prop_name: &str,
        schema_metas: &[SchemaMetadata],
    ) -> bool;

    fn has_element(&self, tag_name: &str, schema_metas: &[SchemaMetadata]) -> bool;

    fn security_context(
        &self,
        element_name: &str,
        prop_name: &str,
        is_attribute: bool,
    ) -> SecurityContext;

    #[inline]
    fn has_non_none_security_context(&self, _prop_name: &str, _is_attribute: bool) -> bool {
        true
    }

    fn all_known_element_names(&self) -> Vec<String>;

    fn get_mapped_prop_name<'a>(&self, prop_name: &'a str) -> &'a str;

    fn get_default_component_element_name(&self) -> &str;

    fn validate_property(&self, name: &str) -> ValidationResult;

    fn validate_attribute(&self, name: &str) -> ValidationResult;

    fn normalize_animation_style_property(&self, prop_name: &str) -> String;

    fn normalize_animation_style_value(
        &self,
        camel_case_prop: &str,
        user_provided_prop: &str,
        val: AnimationStyleInput<'_>,
    ) -> AnimationStyleValueResult;
}

/// This array represents the DOM schema. It encodes inheritance, properties, and events.
///
/// See `_submodules/angular/packages/compiler/src/schema/dom_element_schema_registry.ts`
/// for the full encoding specification.
pub static SCHEMA: &[&str] = &[
    "[Element]|textContent,%ariaActiveDescendantElement,%ariaAtomic,%ariaAutoComplete,%ariaBusy,%ariaChecked,%ariaColCount,%ariaColIndex,%ariaColIndexText,%ariaColSpan,%ariaControlsElements,%ariaCurrent,%ariaDescribedByElements,%ariaDescription,%ariaDetailsElements,%ariaDisabled,%ariaErrorMessageElements,%ariaExpanded,%ariaFlowToElements,%ariaHasPopup,%ariaHidden,%ariaInvalid,%ariaKeyShortcuts,%ariaLabel,%ariaLabelledByElements,%ariaLevel,%ariaLive,%ariaModal,%ariaMultiLine,%ariaMultiSelectable,%ariaOrientation,%ariaOwnsElements,%ariaPlaceholder,%ariaPosInSet,%ariaPressed,%ariaReadOnly,%ariaRelevant,%ariaRequired,%ariaRoleDescription,%ariaRowCount,%ariaRowIndex,%ariaRowIndexText,%ariaRowSpan,%ariaSelected,%ariaSetSize,%ariaSort,%ariaValueMax,%ariaValueMin,%ariaValueNow,%ariaValueText,%classList,className,elementTiming,id,innerHTML,*beforecopy,*beforecut,*beforepaste,*fullscreenchange,*fullscreenerror,*search,*webkitfullscreenchange,*webkitfullscreenerror,outerHTML,%part,#scrollLeft,#scrollTop,slot,*message,*mozfullscreenchange,*mozfullscreenerror,*mozpointerlockchange,*mozpointerlockerror,*webglcontextcreationerror,*webglcontextlost,*webglcontextrestored",
    "[HTMLElement]^[Element]|accessKey,autocapitalize,!autofocus,contentEditable,dir,!draggable,enterKeyHint,!hidden,!inert,innerText,inputMode,lang,nonce,*abort,*animationend,*animationiteration,*animationstart,*auxclick,*beforexrselect,*blur,*cancel,*canplay,*canplaythrough,*change,*click,*close,*contextmenu,*copy,*cuechange,*cut,*dblclick,*drag,*dragend,*dragenter,*dragleave,*dragover,*dragstart,*drop,*durationchange,*emptied,*ended,*error,*focus,*formdata,*gotpointercapture,*input,*invalid,*keydown,*keypress,*keyup,*load,*loadeddata,*loadedmetadata,*loadstart,*lostpointercapture,*mousedown,*mouseenter,*mouseleave,*mousemove,*mouseout,*mouseover,*mouseup,*mousewheel,*paste,*pause,*play,*playing,*pointercancel,*pointerdown,*pointerenter,*pointerleave,*pointermove,*pointerout,*pointerover,*pointerrawupdate,*pointerup,*progress,*ratechange,*reset,*resize,*scroll,*securitypolicyviolation,*seeked,*seeking,*select,*selectionchange,*selectstart,*slotchange,*stalled,*submit,*suspend,*timeupdate,*toggle,*transitioncancel,*transitionend,*transitionrun,*transitionstart,*volumechange,*waiting,*webkitanimationend,*webkitanimationiteration,*webkitanimationstart,*webkittransitionend,*wheel,outerText,popover,!spellcheck,%style,#tabIndex,title,!translate,virtualKeyboardPolicy",
    "abbr,address,article,aside,b,bdi,bdo,cite,content,code,dd,dfn,dt,em,figcaption,figure,footer,header,hgroup,i,kbd,main,mark,nav,noscript,rb,rp,rt,rtc,ruby,s,samp,search,section,small,strong,sub,sup,u,var,wbr^[HTMLElement]|accessKey,autocapitalize,!autofocus,contentEditable,dir,!draggable,enterKeyHint,!hidden,innerText,inputMode,lang,nonce,*abort,*animationend,*animationiteration,*animationstart,*auxclick,*beforexrselect,*blur,*cancel,*canplay,*canplaythrough,*change,*click,*close,*contextmenu,*copy,*cuechange,*cut,*dblclick,*drag,*dragend,*dragenter,*dragleave,*dragover,*dragstart,*drop,*durationchange,*emptied,*ended,*error,*focus,*formdata,*gotpointercapture,*input,*invalid,*keydown,*keypress,*keyup,*load,*loadeddata,*loadedmetadata,*loadstart,*lostpointercapture,*mousedown,*mouseenter,*mouseleave,*mousemove,*mouseout,*mouseover,*mouseup,*mousewheel,*paste,*pause,*play,*playing,*pointercancel,*pointerdown,*pointerenter,*pointerleave,*pointermove,*pointerout,*pointerover,*pointerrawupdate,*pointerup,*progress,*ratechange,*reset,*resize,*scroll,*securitypolicyviolation,*seeked,*seeking,*select,*selectionchange,*selectstart,*slotchange,*stalled,*submit,*suspend,*timeupdate,*toggle,*transitioncancel,*transitionend,*transitionrun,*transitionstart,*volumechange,*waiting,*webkitanimationend,*webkitanimationiteration,*webkitanimationstart,*webkittransitionend,*wheel,outerText,!spellcheck,%style,#tabIndex,title,!translate,virtualKeyboardPolicy",
    "media^[HTMLElement]|!autoplay,!controls,%controlsList,%crossOrigin,#currentTime,!defaultMuted,#defaultPlaybackRate,!disableRemotePlayback,!loop,!muted,*encrypted,*waitingforkey,#playbackRate,preload,!preservesPitch,src,%srcObject,#volume",
    ":svg:^[HTMLElement]|!autofocus,nonce,*abort,*animationend,*animationiteration,*animationstart,*auxclick,*beforexrselect,*blur,*cancel,*canplay,*canplaythrough,*change,*click,*close,*contextmenu,*copy,*cuechange,*cut,*dblclick,*drag,*dragend,*dragenter,*dragleave,*dragover,*dragstart,*drop,*durationchange,*emptied,*ended,*error,*focus,*formdata,*gotpointercapture,*input,*invalid,*keydown,*keypress,*keyup,*load,*loadeddata,*loadedmetadata,*loadstart,*lostpointercapture,*mousedown,*mouseenter,*mouseleave,*mousemove,*mouseout,*mouseover,*mouseup,*mousewheel,*paste,*pause,*play,*playing,*pointercancel,*pointerdown,*pointerenter,*pointerleave,*pointermove,*pointerout,*pointerover,*pointerrawupdate,*pointerup,*progress,*ratechange,*reset,*resize,*scroll,*securitypolicyviolation,*seeked,*seeking,*select,*selectionchange,*selectstart,*slotchange,*stalled,*submit,*suspend,*timeupdate,*toggle,*transitioncancel,*transitionend,*transitionrun,*transitionstart,*volumechange,*waiting,*webkitanimationend,*webkitanimationiteration,*webkitanimationstart,*webkittransitionend,*wheel,%style,#tabIndex",
    ":svg:graphics^:svg:|",
    ":svg:animation^:svg:|*begin,*end,*repeat",
    ":svg:geometry^:svg:|",
    ":svg:componentTransferFunction^:svg:|",
    ":svg:gradient^:svg:|",
    ":svg:textContent^:svg:graphics|",
    ":svg:textPositioning^:svg:textContent|",
    "a^[HTMLElement]|charset,coords,download,hash,host,hostname,href,hreflang,name,password,pathname,ping,port,protocol,referrerPolicy,rel,%relList,rev,search,shape,target,text,type,username",
    "area^[HTMLElement]|alt,coords,download,hash,host,hostname,href,!noHref,password,pathname,ping,port,protocol,referrerPolicy,rel,%relList,search,shape,target,username",
    "audio^media|",
    "br^[HTMLElement]|clear",
    "base^[HTMLElement]|href,target",
    "body^[HTMLElement]|aLink,background,bgColor,link,*afterprint,*beforeprint,*beforeunload,*blur,*error,*focus,*hashchange,*languagechange,*load,*message,*messageerror,*offline,*online,*pagehide,*pageshow,*popstate,*rejectionhandled,*resize,*scroll,*storage,*unhandledrejection,*unload,text,vLink",
    "button^[HTMLElement]|!disabled,formAction,formEnctype,formMethod,!formNoValidate,formTarget,name,popoverTargetAction,%popoverTargetElement,type,value",
    "canvas^[HTMLElement]|#height,#width",
    "content^[HTMLElement]|select",
    "dl^[HTMLElement]|!compact",
    "data^[HTMLElement]|value",
    "datalist^[HTMLElement]|",
    "details^[HTMLElement]|!open",
    "dialog^[HTMLElement]|!open,returnValue",
    "dir^[HTMLElement]|!compact",
    "div^[HTMLElement]|align",
    "embed^[HTMLElement]|align,height,name,src,type,width",
    "fieldset^[HTMLElement]|!disabled,name",
    "font^[HTMLElement]|color,face,size",
    "form^[HTMLElement]|acceptCharset,action,autocomplete,encoding,enctype,method,name,!noValidate,target",
    "frame^[HTMLElement]|frameBorder,longDesc,marginHeight,marginWidth,name,!noResize,scrolling,src",
    "frameset^[HTMLElement]|cols,*afterprint,*beforeprint,*beforeunload,*blur,*error,*focus,*hashchange,*languagechange,*load,*message,*messageerror,*offline,*online,*pagehide,*pageshow,*popstate,*rejectionhandled,*resize,*scroll,*storage,*unhandledrejection,*unload,rows",
    "geolocation^[HTMLElement]|accuracymode,!autolocate,*location,*promptaction,*promptdismiss,*validationstatuschange,!watch",
    "hr^[HTMLElement]|align,color,!noShade,size,width",
    "head^[HTMLElement]|",
    "h1,h2,h3,h4,h5,h6^[HTMLElement]|align",
    "html^[HTMLElement]|version",
    "iframe^[HTMLElement]|align,allow,!allowFullscreen,!allowPaymentRequest,csp,!credentialless,frameBorder,height,loading,longDesc,marginHeight,marginWidth,name,referrerPolicy,%sandbox,scrolling,src,srcdoc,width",
    "img^[HTMLElement]|align,alt,border,%crossOrigin,decoding,#height,#hspace,!isMap,loading,longDesc,lowsrc,name,referrerPolicy,sizes,src,srcset,useMap,#vspace,#width",
    "input^[HTMLElement]|accept,align,alt,autocomplete,!checked,!defaultChecked,defaultValue,dirName,!disabled,%files,formAction,formEnctype,formMethod,!formNoValidate,formTarget,#height,!incremental,!indeterminate,max,#maxLength,min,#minLength,!multiple,name,pattern,placeholder,popoverTargetAction,%popoverTargetElement,!readOnly,!required,selectionDirection,#selectionEnd,#selectionStart,#size,src,step,type,useMap,value,%valueAsDate,#valueAsNumber,#width",
    "li^[HTMLElement]|type,#value",
    "label^[HTMLElement]|htmlFor",
    "legend^[HTMLElement]|align",
    "link^[HTMLElement]|as,charset,%crossOrigin,!disabled,href,hreflang,imageSizes,imageSrcset,integrity,media,referrerPolicy,rel,%relList,rev,%sizes,target,type",
    "map^[HTMLElement]|name",
    "marquee^[HTMLElement]|behavior,bgColor,direction,height,#hspace,#loop,#scrollAmount,#scrollDelay,!trueSpeed,#vspace,width",
    "menu^[HTMLElement]|!compact",
    "meta^[HTMLElement]|content,httpEquiv,media,name,scheme",
    "meter^[HTMLElement]|#high,#low,#max,#min,#optimum,#value",
    "ins,del^[HTMLElement]|cite,dateTime",
    "ol^[HTMLElement]|!compact,!reversed,#start,type",
    "object^[HTMLElement]|align,archive,border,code,codeBase,codeType,data,!declare,height,#hspace,name,standby,type,useMap,#vspace,width",
    "optgroup^[HTMLElement]|!disabled,label",
    "option^[HTMLElement]|!defaultSelected,!disabled,label,!selected,text,value",
    "output^[HTMLElement]|defaultValue,%htmlFor,name,value",
    "p^[HTMLElement]|align",
    "param^[HTMLElement]|name,type,value,valueType",
    "picture^[HTMLElement]|",
    "pre^[HTMLElement]|#width",
    "progress^[HTMLElement]|#max,#value",
    "q,blockquote,cite^[HTMLElement]|",
    "script^[HTMLElement]|!async,charset,%crossOrigin,!defer,event,htmlFor,integrity,!noModule,%referrerPolicy,src,text,type",
    "select^[HTMLElement]|autocomplete,!disabled,#length,!multiple,name,!required,#selectedIndex,#size,value",
    "selectedcontent^[HTMLElement]|",
    "slot^[HTMLElement]|name",
    "source^[HTMLElement]|#height,media,sizes,src,srcset,type,#width",
    "span^[HTMLElement]|",
    "style^[HTMLElement]|!disabled,media,type",
    "search^[HTMLELement]|",
    "caption^[HTMLElement]|align",
    "th,td^[HTMLElement]|abbr,align,axis,bgColor,ch,chOff,#colSpan,headers,height,!noWrap,#rowSpan,scope,vAlign,width",
    "col,colgroup^[HTMLElement]|align,ch,chOff,#span,vAlign,width",
    "table^[HTMLElement]|align,bgColor,border,%caption,cellPadding,cellSpacing,frame,rules,summary,%tFoot,%tHead,width",
    "tr^[HTMLElement]|align,bgColor,ch,chOff,vAlign",
    "tfoot,thead,tbody^[HTMLElement]|align,ch,chOff,vAlign",
    "template^[HTMLElement]|",
    "textarea^[HTMLElement]|autocomplete,#cols,defaultValue,dirName,!disabled,#maxLength,#minLength,name,placeholder,!readOnly,!required,#rows,selectionDirection,#selectionEnd,#selectionStart,value,wrap",
    "time^[HTMLElement]|dateTime",
    "title^[HTMLElement]|text",
    "track^[HTMLElement]|!default,kind,label,src,srclang",
    "ul^[HTMLElement]|!compact,type",
    "unknown^[HTMLElement]|",
    "video^media|!disablePictureInPicture,#height,*enterpictureinpicture,*leavepictureinpicture,!playsInline,poster,#width",
    ":svg:a^:svg:graphics|",
    ":svg:animate^:svg:animation|",
    ":svg:animateMotion^:svg:animation|",
    ":svg:animateTransform^:svg:animation|",
    ":svg:circle^:svg:geometry|",
    ":svg:clipPath^:svg:graphics|",
    ":svg:defs^:svg:graphics|",
    ":svg:desc^:svg:|",
    ":svg:discard^:svg:|",
    ":svg:ellipse^:svg:geometry|",
    ":svg:feBlend^:svg:|",
    ":svg:feColorMatrix^:svg:|",
    ":svg:feComponentTransfer^:svg:|",
    ":svg:feComposite^:svg:|",
    ":svg:feConvolveMatrix^:svg:|",
    ":svg:feDiffuseLighting^:svg:|",
    ":svg:feDisplacementMap^:svg:|",
    ":svg:feDistantLight^:svg:|",
    ":svg:feDropShadow^:svg:|",
    ":svg:feFlood^:svg:|",
    ":svg:feFuncA^:svg:componentTransferFunction|",
    ":svg:feFuncB^:svg:componentTransferFunction|",
    ":svg:feFuncG^:svg:componentTransferFunction|",
    ":svg:feFuncR^:svg:componentTransferFunction|",
    ":svg:feGaussianBlur^:svg:|",
    ":svg:feImage^:svg:|",
    ":svg:feMerge^:svg:|",
    ":svg:feMergeNode^:svg:|",
    ":svg:feMorphology^:svg:|",
    ":svg:feOffset^:svg:|",
    ":svg:fePointLight^:svg:|",
    ":svg:feSpecularLighting^:svg:|",
    ":svg:feSpotLight^:svg:|",
    ":svg:feTile^:svg:|",
    ":svg:feTurbulence^:svg:|",
    ":svg:filter^:svg:|",
    ":svg:foreignObject^:svg:graphics|",
    ":svg:g^:svg:graphics|",
    ":svg:image^:svg:graphics|decoding",
    ":svg:line^:svg:geometry|",
    ":svg:linearGradient^:svg:gradient|",
    ":svg:mpath^:svg:|",
    ":svg:marker^:svg:|",
    ":svg:mask^:svg:|",
    ":svg:metadata^:svg:|",
    ":svg:path^:svg:geometry|",
    ":svg:pattern^:svg:|",
    ":svg:polygon^:svg:geometry|",
    ":svg:polyline^:svg:geometry|",
    ":svg:radialGradient^:svg:gradient|",
    ":svg:rect^:svg:geometry|",
    ":svg:svg^:svg:graphics|#currentScale,#zoomAndPan",
    ":svg:script^:svg:|type",
    ":svg:set^:svg:animation|",
    ":svg:stop^:svg:|",
    ":svg:style^:svg:|!disabled,media,title,type",
    ":svg:switch^:svg:graphics|",
    ":svg:symbol^:svg:|",
    ":svg:tspan^:svg:textPositioning|",
    ":svg:text^:svg:textPositioning|",
    ":svg:textPath^:svg:textContent|",
    ":svg:title^:svg:|",
    ":svg:use^:svg:graphics|",
    ":svg:view^:svg:|#zoomAndPan",
    "data^[HTMLElement]|value",
    "keygen^[HTMLElement]|!autofocus,challenge,!disabled,form,keytype,name",
    "menuitem^[HTMLElement]|type,label,icon,!disabled,!checked,radiogroup,!default",
    "summary^[HTMLElement]|",
    "time^[HTMLElement]|dateTime",
    ":svg:cursor^:svg:|",
    ":math:^[HTMLElement]|!autofocus,nonce,*abort,*animationend,*animationiteration,*animationstart,*auxclick,*beforeinput,*beforematch,*beforetoggle,*beforexrselect,*blur,*cancel,*canplay,*canplaythrough,*change,*click,*close,*contentvisibilityautostatechange,*contextlost,*contextmenu,*contextrestored,*copy,*cuechange,*cut,*dblclick,*drag,*dragend,*dragenter,*dragleave,*dragover,*dragstart,*drop,*durationchange,*emptied,*ended,*error,*focus,*formdata,*gotpointercapture,*input,*invalid,*keydown,*keypress,*keyup,*load,*loadeddata,*loadedmetadata,*loadstart,*lostpointercapture,*mousedown,*mouseenter,*mouseleave,*mousemove,*mouseout,*mouseover,*mouseup,*mousewheel,*paste,*pause,*play,*playing,*pointercancel,*pointerdown,*pointerenter,*pointerleave,*pointermove,*pointerout,*pointerover,*pointerrawupdate,*pointerup,*progress,*ratechange,*reset,*resize,*scroll,*scrollend,*securitypolicyviolation,*seeked,*seeking,*select,*selectionchange,*selectstart,*slotchange,*stalled,*submit,*suspend,*timeupdate,*toggle,*transitioncancel,*transitionend,*transitionrun,*transitionstart,*volumechange,*waiting,*webkitanimationend,*webkitanimationiteration,*webkitanimationstart,*webkittransitionend,*wheel,%style,#tabIndex",
    ":math:math^:math:|",
    ":math:maction^:math:|",
    ":math:menclose^:math:|",
    ":math:merror^:math:|",
    ":math:mfenced^:math:|",
    ":math:mfrac^:math:|",
    ":math:mi^:math:|",
    ":math:mmultiscripts^:math:|",
    ":math:mn^:math:|",
    ":math:mo^:math:|",
    ":math:mover^:math:|",
    ":math:mpadded^:math:|",
    ":math:mphantom^:math:|",
    ":math:mroot^:math:|",
    ":math:mrow^:math:|",
    ":math:ms^:math:|",
    ":math:mspace^:math:|",
    ":math:msqrt^:math:|",
    ":math:mstyle^:math:|",
    ":math:msub^:math:|",
    ":math:msubsup^:math:|",
    ":math:msup^:math:|",
    ":math:mtable^:math:|",
    ":math:mtd^:math:|",
    ":math:mtext^:math:|",
    ":math:mtr^:math:|",
    ":math:munder^:math:|",
    ":math:munderover^:math:|",
    ":math:semantics^:math:|",
];

const ATTR_TO_PROP_PAIRS: &[(&str, &str)] = &[
    ("class", "className"),
    ("for", "htmlFor"),
    ("formaction", "formAction"),
    ("innerHtml", "innerHTML"),
    ("readonly", "readOnly"),
    ("tabindex", "tabIndex"),
    // https://www.w3.org/TR/wai-aria-1.3/#accessibilityroleandproperties-correspondence
    ("aria-activedescendant", "ariaActiveDescendantElement"),
    ("aria-atomic", "ariaAtomic"),
    ("aria-autocomplete", "ariaAutoComplete"),
    ("aria-busy", "ariaBusy"),
    ("aria-checked", "ariaChecked"),
    ("aria-colcount", "ariaColCount"),
    ("aria-colindex", "ariaColIndex"),
    ("aria-colindextext", "ariaColIndexText"),
    ("aria-colspan", "ariaColSpan"),
    ("aria-controls", "ariaControlsElements"),
    ("aria-current", "ariaCurrent"),
    ("aria-describedby", "ariaDescribedByElements"),
    ("aria-description", "ariaDescription"),
    ("aria-details", "ariaDetailsElements"),
    ("aria-disabled", "ariaDisabled"),
    ("aria-errormessage", "ariaErrorMessageElements"),
    ("aria-expanded", "ariaExpanded"),
    ("aria-flowto", "ariaFlowToElements"),
    ("aria-haspopup", "ariaHasPopup"),
    ("aria-hidden", "ariaHidden"),
    ("aria-invalid", "ariaInvalid"),
    ("aria-keyshortcuts", "ariaKeyShortcuts"),
    ("aria-label", "ariaLabel"),
    ("aria-labelledby", "ariaLabelledByElements"),
    ("aria-level", "ariaLevel"),
    ("aria-live", "ariaLive"),
    ("aria-modal", "ariaModal"),
    ("aria-multiline", "ariaMultiLine"),
    ("aria-multiselectable", "ariaMultiSelectable"),
    ("aria-orientation", "ariaOrientation"),
    ("aria-owns", "ariaOwnsElements"),
    ("aria-placeholder", "ariaPlaceholder"),
    ("aria-posinset", "ariaPosInSet"),
    ("aria-pressed", "ariaPressed"),
    ("aria-readonly", "ariaReadOnly"),
    ("aria-required", "ariaRequired"),
    ("aria-roledescription", "ariaRoleDescription"),
    ("aria-rowcount", "ariaRowCount"),
    ("aria-rowindex", "ariaRowIndex"),
    ("aria-rowindextext", "ariaRowIndexText"),
    ("aria-rowspan", "ariaRowSpan"),
    ("aria-selected", "ariaSelected"),
    ("aria-setsize", "ariaSetSize"),
    ("aria-sort", "ariaSort"),
    ("aria-valuemax", "ariaValueMax"),
    ("aria-valuemin", "ariaValueMin"),
    ("aria-valuenow", "ariaValueNow"),
    ("aria-valuetext", "ariaValueText"),
];

static ATTR_TO_PROP: OnceLock<FxHashMap<&'static str, &'static str>> = OnceLock::new();
static PROP_TO_ATTR: OnceLock<FxHashMap<&'static str, &'static str>> = OnceLock::new();

/// Returns the DOM attribute-to-property mapping (`_ATTR_TO_PROP` in Angular TS).
pub fn attr_to_prop() -> &'static FxHashMap<&'static str, &'static str> {
    ATTR_TO_PROP.get_or_init(|| ATTR_TO_PROP_PAIRS.iter().copied().collect())
}

/// Alias matching Angular's exported `_ATTR_TO_PROP` map.
#[allow(non_snake_case)]
pub fn _ATTR_TO_PROP() -> &'static FxHashMap<&'static str, &'static str> {
    attr_to_prop()
}

fn attr_to_prop_map() -> &'static FxHashMap<&'static str, &'static str> {
    attr_to_prop()
}

fn prop_to_attr_map() -> &'static FxHashMap<&'static str, &'static str> {
    PROP_TO_ATTR.get_or_init(|| {
        ATTR_TO_PROP_PAIRS
            .iter()
            .map(|&(attr, prop)| (prop, attr))
            .collect()
    })
}

struct ParsedSchema {
    schema: FxHashMap<String, FxHashMap<&'static str, &'static str>>,
    event_schema: FxHashMap<String, FxHashSet<&'static str>>,
    all_known_events: FxHashSet<&'static str>,
}

static PARSED_SCHEMA: OnceLock<ParsedSchema> = OnceLock::new();

fn parsed_schema() -> &'static ParsedSchema {
    PARSED_SCHEMA.get_or_init(|| {
        let mut schema: FxHashMap<String, FxHashMap<&'static str, &'static str>> =
            FxHashMap::default();
        let mut event_schema: FxHashMap<String, FxHashSet<&'static str>> = FxHashMap::default();

        for &encoded_type in SCHEMA {
            let mut prop_map: FxHashMap<&'static str, &'static str> = FxHashMap::default();
            let mut events: FxHashSet<&'static str> = FxHashSet::default();

            let (str_type, str_properties) = encoded_type
                .split_once('|')
                .expect("invalid SCHEMA entry: missing '|'");
            let (type_names, super_name) = match str_type.split_once('^') {
                Some((names, super_name)) => (names, Some(super_name)),
                None => (str_type, None),
            };

            if let Some(super_name) = super_name.filter(|s| !s.is_empty()) {
                let super_lower = super_name.to_ascii_lowercase();
                if let Some(super_type) = schema.get(super_lower.as_str()) {
                    for (&prop, &val) in super_type {
                        prop_map.insert(prop, val);
                    }
                }
                if let Some(super_events) = event_schema.get(super_lower.as_str()) {
                    for &super_event in super_events {
                        events.insert(super_event);
                    }
                }
            }

            for property in str_properties.split(',') {
                if let Some(first) = property.as_bytes().first().copied() {
                    match first {
                        b'*' => {
                            events.insert(&property[1..]);
                        }
                        b'!' => {
                            prop_map.insert(&property[1..], BOOLEAN);
                        }
                        b'#' => {
                            prop_map.insert(&property[1..], NUMBER);
                        }
                        b'%' => {
                            prop_map.insert(&property[1..], OBJECT);
                        }
                        _ => {
                            prop_map.insert(property, STRING);
                        }
                    }
                }
            }

            for tag in type_names.split(',') {
                let tag_lower = tag.to_ascii_lowercase();
                schema.insert(tag_lower.clone(), prop_map.clone());
                event_schema.insert(tag_lower, events.clone());
            }
        }

        let all_known_events = event_schema
            .values()
            .flat_map(|events| events.iter().copied())
            .collect();

        ParsedSchema {
            schema,
            event_schema,
            all_known_events,
        }
    })
}

fn split_ns_name(element_name: &str) -> (Option<&str>, &str) {
    if !element_name.starts_with(':') {
        return (None, element_name);
    }
    match element_name[1..].find(':') {
        Some(offset) if offset > 0 => {
            let colon_index = offset + 1;
            (
                Some(&element_name[1..colon_index]),
                &element_name[colon_index + 1..],
            )
        }
        _ => (None, element_name),
    }
}

fn is_ng_container(tag_name: &str) -> bool {
    split_ns_name(tag_name).1 == "ng-container"
}

fn is_ng_content(tag_name: &str) -> bool {
    split_ns_name(tag_name).1 == "ng-content"
}

fn is_ng_template(tag_name: &str) -> bool {
    split_ns_name(tag_name).1 == "ng-template"
}

fn normalize_tag_name(tag_name: &str) -> Cow<'_, str> {
    if !tag_name.starts_with(':') && !tag_name.bytes().any(|b| b.is_ascii_uppercase()) {
        return Cow::Borrowed(tag_name);
    }
    if !tag_name.bytes().any(|b| b.is_ascii_uppercase()) {
        let (ns, name) = split_ns_name(tag_name);
        return match ns {
            Some(ns) if ns == SVG_NAMESPACE || ns == MATH_ML_NAMESPACE => Cow::Borrowed(tag_name),
            _ => Cow::Borrowed(name),
        };
    }
    let tag_name_lower = tag_name.to_ascii_lowercase();
    let (ns, name) = split_ns_name(&tag_name_lower);
    match ns {
        Some(ns) if ns == SVG_NAMESPACE || ns == MATH_ML_NAMESPACE => {
            Cow::Owned(format!(":{ns}:{name}"))
        }
        _ => Cow::Owned(name.to_owned()),
    }
}

#[inline]
fn starts_with_ascii_on(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].eq_ignore_ascii_case(&b'o') && bytes[1].eq_ignore_ascii_case(&b'n')
}

fn dash_case_to_camel_case(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut bytes = input.as_bytes().iter().copied().peekable();
    while let Some(b) = bytes.next() {
        if b == b'-' {
            let mut dash_count = 1usize;
            while bytes.peek() == Some(&b'-') {
                bytes.next();
                dash_count += 1;
            }
            match bytes.peek().copied() {
                Some(next) if next.is_ascii_lowercase() || next.is_ascii_digit() => {
                    bytes.next();
                    result.push(next.to_ascii_uppercase() as char);
                }
                _ => {
                    for _ in 0..dash_count {
                        result.push('-');
                    }
                }
            }
        } else {
            result.push(b as char);
        }
    }
    result
}

fn is_number_without_unit(val: &str) -> bool {
    let mut chars = val.as_bytes().iter().copied().peekable();
    if matches!(chars.peek(), Some(b'+' | b'-')) {
        chars.next();
    }
    let mut has_digit_or_dot = false;
    while let Some(b) = chars.peek().copied() {
        if b.is_ascii_digit() || b == b'.' {
            has_digit_or_dot = true;
            chars.next();
        } else {
            break;
        }
    }
    has_digit_or_dot && chars.next().is_none()
}

fn is_pixel_dimension_style(prop: &str) -> bool {
    matches!(
        prop,
        "width"
            | "height"
            | "minWidth"
            | "minHeight"
            | "maxWidth"
            | "maxHeight"
            | "left"
            | "top"
            | "bottom"
            | "right"
            | "fontSize"
            | "outlineWidth"
            | "outlineOffset"
            | "paddingTop"
            | "paddingLeft"
            | "paddingBottom"
            | "paddingRight"
            | "marginTop"
            | "marginLeft"
            | "marginBottom"
            | "marginRight"
            | "borderRadius"
            | "borderWidth"
            | "borderTopWidth"
            | "borderLeftWidth"
            | "borderRightWidth"
            | "borderBottomWidth"
            | "textIndent"
    )
}

/// Port of Angular's `DomElementSchemaRegistry`.
#[derive(Debug, Default, Clone, Copy)]
pub struct DomElementSchemaRegistry;

impl DomElementSchemaRegistry {
    pub fn new() -> Self {
        Self
    }

    pub fn all_known_attributes_of_element(&self, tag_name: &str) -> Vec<&'static str> {
        let parsed = parsed_schema();
        let normalized_tag = normalize_tag_name(tag_name);
        let Some(element_properties) = parsed
            .schema
            .get(normalized_tag.as_ref())
            .or_else(|| parsed.schema.get("unknown"))
        else {
            return Vec::new();
        };
        let prop_to_attr = prop_to_attr_map();
        element_properties
            .keys()
            .map(|&prop| prop_to_attr.get(prop).copied().unwrap_or(prop))
            .collect()
    }

    pub fn all_known_events_of_element(&self, tag_name: &str) -> Vec<&'static str> {
        let parsed = parsed_schema();
        let normalized_tag = normalize_tag_name(tag_name);
        parsed
            .event_schema
            .get(normalized_tag.as_ref())
            .map_or_else(Vec::new, |events| events.iter().copied().collect())
    }

    pub fn is_known_event_of_any_element(&self, event_name: &str) -> bool {
        let parsed = parsed_schema();
        if !event_name.bytes().any(|b| b.is_ascii_uppercase()) {
            return parsed.all_known_events.contains(event_name);
        }
        let lower = event_name.to_ascii_lowercase();
        parsed.all_known_events.contains(lower.as_str())
    }
}

impl ElementSchemaRegistry for DomElementSchemaRegistry {
    fn has_property(
        &self,
        tag_name: &str,
        prop_name: &str,
        schema_metas: &[SchemaMetadata],
    ) -> bool {
        if schema_metas
            .iter()
            .any(|schema| schema.name == NO_ERRORS_SCHEMA.name)
        {
            return true;
        }

        let normalized_tag = normalize_tag_name(tag_name);
        if normalized_tag.contains('-') {
            if is_ng_container(&normalized_tag)
                || is_ng_content(&normalized_tag)
                || is_ng_template(&normalized_tag)
            {
                return false;
            }

            if schema_metas
                .iter()
                .any(|schema| schema.name == CUSTOM_ELEMENTS_SCHEMA.name)
            {
                // Can't tell now as we don't know which properties a custom element will get
                // once it is instantiated.
                return true;
            }
        }

        let parsed = parsed_schema();
        let element_properties = parsed
            .schema
            .get(normalized_tag.as_ref())
            .or_else(|| parsed.schema.get("unknown"))
            .expect("schema must contain 'unknown'");
        element_properties.contains_key(prop_name)
    }

    fn has_element(&self, tag_name: &str, schema_metas: &[SchemaMetadata]) -> bool {
        if schema_metas
            .iter()
            .any(|schema| schema.name == NO_ERRORS_SCHEMA.name)
        {
            return true;
        }

        let normalized_tag = normalize_tag_name(tag_name);
        if normalized_tag.contains('-') {
            if is_ng_container(&normalized_tag)
                || is_ng_content(&normalized_tag)
                || is_ng_template(&normalized_tag)
            {
                return true;
            }

            if schema_metas
                .iter()
                .any(|schema| schema.name == CUSTOM_ELEMENTS_SCHEMA.name)
            {
                // Allow any custom elements.
                return true;
            }
        }

        parsed_schema().schema.contains_key(normalized_tag.as_ref())
    }

    fn security_context(
        &self,
        element_name: &str,
        prop_name: &str,
        is_attribute: bool,
    ) -> SecurityContext {
        let mapped_prop = if is_attribute {
            // NB: For security purposes, use the mapped property name, not the attribute name.
            self.get_mapped_prop_name(prop_name)
        } else {
            prop_name
        };

        let (ns, name) = split_ns_name(element_name);
        check_security_context(name, mapped_prop, ns)
    }

    #[inline]
    fn has_non_none_security_context(&self, prop_name: &str, is_attribute: bool) -> bool {
        let mapped_prop = if is_attribute {
            self.get_mapped_prop_name(prop_name)
        } else {
            prop_name
        };
        prop_has_any_security_context(mapped_prop)
    }

    fn all_known_element_names(&self) -> Vec<String> {
        parsed_schema().schema.keys().cloned().collect()
    }

    fn get_mapped_prop_name<'a>(&self, prop_name: &'a str) -> &'a str {
        attr_to_prop_map().get(prop_name).copied().unwrap_or(prop_name)
    }

    #[allow(clippy::unnecessary_literal_bound)]
    fn get_default_component_element_name(&self) -> &str {
        "ng-component"
    }

    fn validate_property(&self, name: &str) -> ValidationResult {
        if name.starts_with(':') {
            return ValidationResult {
                error: true,
                msg: Some(format!(
                    "Invalid property name '{name}'. Property names cannot start with a colon."
                )),
            };
        }
        let local_name = match name.rfind(':') {
            Some(colon_idx) => &name[colon_idx + 1..],
            None => name,
        };
        if starts_with_ascii_on(local_name) {
            let event_name = &local_name[2..];
            let msg = format!(
                "Binding to event property '{name}' is disallowed for security reasons, \
                 please use ({event_name})=...\n\
                 If '{name}' is a directive input, make sure the directive is imported by the current module."
            );
            ValidationResult {
                error: true,
                msg: Some(msg),
            }
        } else {
            ValidationResult {
                error: false,
                msg: None,
            }
        }
    }

    fn validate_attribute(&self, name: &str) -> ValidationResult {
        if name.starts_with(':') {
            return ValidationResult {
                error: true,
                msg: Some(format!(
                    "Invalid attribute name '{name}'. Attribute names cannot start with a colon."
                )),
            };
        }
        let local_name = match name.rfind(':') {
            Some(colon_idx) => &name[colon_idx + 1..],
            None => name,
        };
        if starts_with_ascii_on(local_name) {
            let event_name = &local_name[2..];
            let msg = format!(
                "Binding to event attribute '{name}' is disallowed for security reasons, \
                 please use ({event_name})=..."
            );
            ValidationResult {
                error: true,
                msg: Some(msg),
            }
        } else {
            ValidationResult {
                error: false,
                msg: None,
            }
        }
    }

    fn normalize_animation_style_property(&self, prop_name: &str) -> String {
        dash_case_to_camel_case(prop_name)
    }

    fn normalize_animation_style_value(
        &self,
        camel_case_prop: &str,
        user_provided_prop: &str,
        val: AnimationStyleInput<'_>,
    ) -> AnimationStyleValueResult {
        let mut unit = "";
        let str_val = val.to_string();
        let trimmed = str_val.trim();
        let mut error_msg: Option<String> = None;

        let is_zero = match val {
            AnimationStyleInput::Number(n) => n == 0.0,
            AnimationStyleInput::Str(s) => s == "0",
        };

        if is_pixel_dimension_style(camel_case_prop) && !is_zero {
            match val {
                AnimationStyleInput::Number(_) => {
                    unit = "px";
                }
                AnimationStyleInput::Str(s) => {
                    if is_number_without_unit(s) {
                        error_msg = Some(format!(
                            "Please provide a CSS unit value for {user_provided_prop}:{s}"
                        ));
                    }
                }
            }
        }

        AnimationStyleValueResult {
            error: error_msg,
            value: format!("{trimmed}{unit}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::dom_security::{element_name, is_trusted_types_sink};

    #[test]
    fn test_has_property_and_inheritance() {
        let registry = DomElementSchemaRegistry::new();
        assert!(registry.has_property("div", "id", &[]));
        assert!(registry.has_property("div", "className", &[]));
        assert!(registry.has_property("div", "innerHTML", &[]));
        assert!(registry.has_property("div", "align", &[]));
        assert!(!registry.has_property("div", "href", &[]));
        assert!(registry.has_property("a", "href", &[]));
        assert!(registry.has_property("audio", "src", &[]));
        assert!(registry.has_property(":svg:circle", "style", &[]));
        assert!(registry.has_property("search", "id", &[]));
        assert!(registry.has_property("my-custom-el", "foo", &[CUSTOM_ELEMENTS_SCHEMA]));
        assert!(!registry.has_property("my-custom-el", "foo", &[]));
        assert!(!registry.has_property("ng-container", "foo", &[CUSTOM_ELEMENTS_SCHEMA]));
        assert!(registry.has_property("unknown-tag", "anything", &[NO_ERRORS_SCHEMA]));
    }

    #[test]
    fn test_has_element() {
        let registry = DomElementSchemaRegistry::new();
        assert!(registry.has_element("div", &[]));
        assert!(registry.has_element("DIV", &[]));
        assert!(registry.has_element(":svg:svg", &[]));
        assert!(registry.has_element(":math:math", &[]));
        assert!(!registry.has_element("my-element", &[]));
        assert!(registry.has_element("my-element", &[CUSTOM_ELEMENTS_SCHEMA]));
        assert!(registry.has_element("ng-template", &[]));
        assert!(registry.has_element("ng-container", &[]));
        assert!(registry.has_element("ng-content", &[]));
    }

    #[test]
    fn test_security_context() {
        let registry = DomElementSchemaRegistry::new();
        assert_eq!(
            registry.security_context("div", "innerHtml", true),
            SecurityContext::Html
        );
        assert_eq!(
            registry.security_context("div", "innerHTML", false),
            SecurityContext::Html
        );
        assert_eq!(
            registry.security_context("a", "href", true),
            SecurityContext::Url
        );
        assert_eq!(
            registry.security_context(":svg:a", "href", true),
            SecurityContext::Url
        );
        assert_eq!(
            registry.security_context("iframe", "src", true),
            SecurityContext::ResourceUrl
        );
        assert_eq!(
            registry.security_context("iframe", "sandbox", true),
            SecurityContext::AttributeNoBinding
        );
        assert_eq!(
            registry.security_context("animate", "attributeName", true),
            SecurityContext::AttributeNoBinding
        );
        assert_eq!(
            registry.security_context("div", "title", true),
            SecurityContext::None
        );
    }

    #[test]
    fn test_mapped_prop_name_and_helpers() {
        let registry = DomElementSchemaRegistry::new();
        assert_eq!(registry.get_mapped_prop_name("class"), "className");
        assert_eq!(registry.get_mapped_prop_name("for"), "htmlFor");
        assert_eq!(registry.get_mapped_prop_name("aria-label"), "ariaLabel");
        assert_eq!(registry.get_mapped_prop_name("unknown"), "unknown");

        assert_eq!(element_name(":svg:circle"), "circle");
        assert_eq!(element_name("div"), "div");

        assert!(is_trusted_types_sink("div", "innerHTML"));
        assert!(is_trusted_types_sink("iframe", "src"));
        assert!(!is_trusted_types_sink("a", "href"));
        assert!(registry.is_known_event_of_any_element("webkitAnimationEnd"));
    }
}
