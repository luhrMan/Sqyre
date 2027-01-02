#![forbid(unsafe_code)]

//! `#[derive(Fields)]`: a saved type's field table and visits, read from the
//! type itself.
//!
//! For each field: the wire key from serde (`rename`, else the field name),
//! required when serde gives it no default, the kind and unit from the field
//! type's `FieldType` (or `kind` / `output`), the label from the field name
//! (or `label`), the help from its doc comment (required), the order from
//! declaration, and a group from a `#[serde(flatten)]` member. A member
//! flattened through a serde `with` module is one field instead, written
//! under keys other than its own: its kind must be a `OneOf` or a `Toggle`.
//!
//! The `#[field(...)]` attributes are a closed set: `kind = <FieldKind>`,
//! `output = <BindingRole variant>`, `label = "…"`, `advanced`,
//! `not_in_form` (saved and checked, but set outside its form),
//! `section = "…"` (the form section this field and the struct's own fields
//! after it are in), `summary = tree | tip`, `needed` and `skip`. A `#[serde(skip)]` field is
//! not a wire field and is skipped too.
//!
//! Each saved field also gets an id, a `FieldId<Self>` constant named after
//! it in capitals (`WaitTilFoundConfig::MAX_ITERATIONS`). `Visit::ignores`
//! asks the type's `Unused` rule about its own fields and or-s in the rules
//! of its flattened members. `Differs` compares its advanced fields, and
//! `Visit::changed` asks it against what new values of the type start as:
//! the one `NewValues` has, else the type's `Default`, which a type with
//! advanced fields of its own must have.
//!
//! On an enum whose variants each hold one value, it derives the
//! alternatives a `OneOf` field is written under (one entry per variant,
//! keyed by serde's `rename` or the variant's name in lowercase, as serde's
//! `rename_all = "lowercase"` writes it), and the enum's field value: the
//! chosen alternative's spec and value.
//!
//! Generated code names the domain only through
//! `::sqyre_domain::__private`.

use std::collections::HashSet;

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{parse_macro_input, Attribute, Data, DeriveInput, Expr, Fields, Ident, LitStr, Type};

/// Derives `Fields`, `Visit` and the field ids for a struct of saved
/// fields, or `Fields` for an enum of alternatives; see the crate docs.
#[proc_macro_derive(Fields, attributes(field))]
pub fn derive_fields(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives the renderer's `View` for a view-state type (the root value,
/// a page, a list row): a struct shows each field in its
/// `#[field(place = …)]` place (or inherits the current place when a
/// field carries no `place`), an enum shows its one held value. Its
/// only attribute is `place`; a saved type's `#[derive(Fields)]`
/// attributes are rejected here, and `Fields` rejects `place`.
/// Placed fields show in panel-safe order (toolbar, status, left,
/// right, then unplaced fields, then centre, then window) whatever
/// the declaration order: egui panels reserve as they show, so the
/// centre panel must come after every side panel. Generated code
/// names `::sqyre_ui::__private` only.
#[proc_macro_derive(View, attributes(field))]
pub fn derive_view(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_view(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

const VIEW_ATTRIBUTES: &str = "place";
/// What `#[derive(Fields)]` takes in `#[field(...)]`.
const FIELD_ATTRIBUTES: &[&str] = &[
    "kind",
    "output",
    "label",
    "advanced",
    "not_in_form",
    "section",
    "summary",
    "needed",
    "skip",
];

fn expand_view(input: &DeriveInput) -> syn::Result<TokenStream2> {
    if input.attrs.iter().any(|attr| attr.path().is_ident("field")) {
        return Err(syn::Error::new(
            input.ident.span(),
            "`#[field(...)]` belongs on fields, not the type",
        ));
    }
    let p = quote!(::sqyre_ui::__private);
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let name = &input.ident;
    let show = match &input.data {
        Data::Struct(data) => {
            let Fields::Named(named) = &data.fields else {
                return Err(syn::Error::new(
                    input.ident.span(),
                    "`#[derive(View)]` is for structs with named fields, or enums of variants",
                ));
            };
            let entries = named
                .named
                .iter()
                .map(|f| {
                    let ident = f.ident.as_ref().expect("named field");
                    let raw = ident.to_string();
                    let segment = raw.strip_prefix("r#").unwrap_or(&raw).to_string();
                    let segment = quote!(#p::Segment::Named(#segment));
                    let place = view_place(f)?;
                    let call = match &place {
                        Some((ViewPlace::Left, _)) => {
                            quote!(cx.bar(#segment, &mut self.#ident);)
                        }
                        // Its view says what the closed panel's strip shows.
                        Some((ViewPlace::Right, _)) => {
                            quote!(cx.side(#segment, &mut self.#ident);)
                        }
                        Some((
                            ViewPlace::Toolbar | ViewPlace::Center | ViewPlace::Window,
                            place,
                        )) => {
                            let room = quote!(#p::Room::#place);
                            quote!(cx.place(#room, #segment, &mut self.#ident);)
                        }
                        None => quote!(cx.show_child(#segment, &mut self.#ident);),
                    };
                    Ok((place, call))
                })
                .collect::<syn::Result<Vec<_>>>()?;
            // One panel per place per view (Window repeats: its id
            // is the field's path). A second literal-id panel would
            // share the first one's persisted state under an egui
            // id-clash warning; reject it here instead.
            let mut seen: HashSet<ViewPlace> = HashSet::new();
            for (place, _) in &entries {
                let Some((kind, ident)) = place else {
                    continue;
                };
                if *kind == ViewPlace::Window {
                    continue;
                }
                if !seen.insert(*kind) {
                    return Err(syn::Error::new(
                        ident.span(),
                        format!(
                            "duplicate `place = {}`: a view shows one panel per place \
                             (Window may repeat)",
                            kind.name()
                        ),
                    ));
                }
            }
            // Panel-safe order: side panels first (toolbar, left,
            // right), then unplaced fields (their placed
            // descendants still land before the centre), then the
            // centre panel, then windows. Declaration order only
            // breaks ties within one rank.
            let mut panels: Vec<(u8, TokenStream2)> = entries
                .iter()
                .filter_map(|(place, call)| {
                    let rank = place.as_ref().map(|(kind, _)| kind.rank())?;
                    (rank < ViewPlace::Center.rank()).then_some((rank, call.clone()))
                })
                .collect();
            panels.sort_by_key(|(rank, _)| *rank);
            let unplaced = entries
                .iter()
                .filter(|(place, _)| place.is_none())
                .map(|(_, call)| call.clone());
            let centre = entries.iter().filter(|(place, _)| {
                place
                    .as_ref()
                    .is_some_and(|(kind, _)| *kind == ViewPlace::Center)
            });
            let windows = entries.iter().filter(|(place, _)| {
                place
                    .as_ref()
                    .is_some_and(|(kind, _)| kind.rank() > ViewPlace::Center.rank())
            });
            let calls: Vec<TokenStream2> = panels
                .into_iter()
                .map(|(_, call)| call)
                .chain(unplaced)
                .chain(centre.map(|(_, call)| call.clone()))
                .chain(windows.map(|(_, call)| call.clone()))
                .collect();
            quote!(#(#calls)*)
        }
        Data::Enum(data) => {
            let arms = data
                .variants
                .iter()
                .map(|variant| {
                    let ident = &variant.ident;
                    match &variant.fields {
                        Fields::Unnamed(one) if one.unnamed.len() == 1 => {
                            Ok(quote!(Self::#ident(inner) => inner.show(cx),))
                        }
                        Fields::Unit => Ok(quote!(Self::#ident => {},)),
                        _ => Err(syn::Error::new(
                            variant.ident.span(),
                            "a view variant holds one value, or none: `Variant(Type)`",
                        )),
                    }
                })
                .collect::<syn::Result<Vec<_>>>()?;
            quote!(match self { #(#arms)* })
        }
        Data::Union(_) => {
            return Err(syn::Error::new(
                input.ident.span(),
                "`#[derive(View)]` is for structs with named fields, or enums of variants",
            ))
        }
    };
    Ok(quote! {
        impl #impl_generics #p::View for #name #ty_generics #where_clause {
            fn show(&mut self, cx: &mut #p::ShowCx<'_>) {
                #show
            }
        }
    })
}

const VIEW_PLACES: &str = "Toolbar, Left, Center, Right, Window";

/// A validated `place` name, with its panel-safe show rank: side
/// panels in outermost-first order, then the centre, then windows.
/// Parses once in `view_place`, so ordering and duplicate checks
/// never see an unknown name.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ViewPlace {
    Toolbar,
    Left,
    Center,
    Right,
    Window,
}

impl ViewPlace {
    fn from_ident(place: &Ident) -> Option<Self> {
        match place.to_string().as_str() {
            "Toolbar" => Some(Self::Toolbar),
            "Left" => Some(Self::Left),
            "Center" => Some(Self::Center),
            "Right" => Some(Self::Right),
            "Window" => Some(Self::Window),
            _ => None,
        }
    }

    const fn rank(self) -> u8 {
        match self {
            Self::Toolbar => 0,
            Self::Left => 1,
            Self::Right => 2,
            Self::Center => 3,
            Self::Window => 4,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Toolbar => "Toolbar",
            Self::Left => "Left",
            Self::Center => "Center",
            Self::Right => "Right",
            Self::Window => "Window",
        }
    }
}

/// The `place` of one view field, if it carries one. Any other
/// `#[field(...)]` attribute is a `Fields` attribute and is rejected.
fn view_place(f: &syn::Field) -> syn::Result<Option<(ViewPlace, Ident)>> {
    let mut place = None;
    for attr in &f.attrs {
        if !attr.path().is_ident("field") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            let Some(name) = meta.path.get_ident().map(Ident::to_string) else {
                return Err(meta.error(format!(
                    "unknown `field` attribute; expected one of: {VIEW_ATTRIBUTES}"
                )));
            };
            if FIELD_ATTRIBUTES.contains(&name.as_str()) {
                return Err(meta.error(format!(
                    "`{name}` is #[derive(Fields)]'s; a view field takes only `place`"
                )));
            }
            match name.as_str() {
                "place" => {
                    let ident: Ident = meta.value()?.parse()?;
                    let Some(kind) = ViewPlace::from_ident(&ident) else {
                        return Err(syn::Error::new(
                            ident.span(),
                            format!("unknown place `{ident}`; expected one of: {VIEW_PLACES}"),
                        ));
                    };
                    place = Some((kind, ident));
                    Ok(())
                }
                other => Err(meta.error(format!(
                    "unknown `field` attribute `{other}`; expected one of: {VIEW_ATTRIBUTES}"
                ))),
            }
        })?;
    }
    Ok(place)
}

/// Where a field shows outside the editor.
enum Summary {
    Never,
    Tree,
    Tip,
}

/// Which side of its form a field is on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FormSide {
    Basic,
    Advanced,
    Nowhere,
}

/// One field of the struct, as its attributes describe it.
struct Field {
    ident: Ident,
    ty: Type,
    span: Span,
    /// Not a wire field: no spec, no visit.
    skip: bool,
    /// A `#[serde(flatten)]` member with no `with`: its fields are this
    /// struct's group.
    flatten: bool,
    /// Its wire form is a serde `with` module.
    with: bool,
    /// One field flattened through its `with` module: written under its
    /// alternatives' keys, never its own.
    unwritten_key: bool,
    key: String,
    label: String,
    help: String,
    kind: Option<Expr>,
    output: Option<Ident>,
    required: bool,
    needed: bool,
    side: FormSide,
    section: Option<String>,
    summary: Summary,
}

/// What the container's `#[serde(...)]` says that applies to every field.
struct Container {
    /// `#[serde(default)]` on the struct: no field is required.
    default: bool,
}

fn expand(input: &DeriveInput) -> syn::Result<TokenStream2> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new(
            input.generics.span(),
            "`#[derive(Fields)]` does not take generic types",
        ));
    }
    let data =
        match &input.data {
            Data::Struct(data) => data,
            Data::Enum(data) => return expand_alternatives(input, data),
            Data::Union(_) => return Err(syn::Error::new(
                input.ident.span(),
                "`#[derive(Fields)]` is for structs with named fields, or enums of alternatives",
            )),
        };
    let Fields::Named(named) = &data.fields else {
        return Err(syn::Error::new(
            input.ident.span(),
            "`#[derive(Fields)]` is for structs with named fields",
        ));
    };
    let container = container(&input.attrs)?;
    let mut fields = named
        .named
        .iter()
        .map(|f| field(f, &container))
        .collect::<syn::Result<Vec<_>>>()?;
    // A section runs until the next one.
    let mut section = None;
    for f in &mut fields {
        section = f.section.take().or(section);
        f.section.clone_from(&section);
    }

    let name = &input.ident;
    let p = quote!(::sqyre_domain::__private);
    let wire: Vec<&Field> = fields.iter().filter(|f| !f.skip).collect();

    // Each wire field's place in FIELDS: the lengths before it.
    let mut offset = quote!(0usize);
    let mut lens = Vec::new();
    let mut parts = Vec::new();
    let mut visits = Vec::new();
    let mut visits_mut = Vec::new();
    let mut member_ignores = Vec::new();
    let mut ids = Vec::new();
    let mut own_unused = Vec::new();
    let mut own_differs = Vec::new();
    let mut member_differs = Vec::new();
    let mut member_changed = Vec::new();
    for f in &wire {
        let ident = &f.ident;
        let ty = &f.ty;
        if f.flatten {
            let len = quote!(<#ty as #p::Fields>::FIELDS.len());
            parts.push(quote!(<#ty as #p::Fields>::FIELDS));
            visits.push(quote!(<#ty as #p::Visit>::visit(#ident, visitor);));
            visits_mut.push(quote!(<#ty as #p::Visit>::visit_mut(#ident, visitor);));
            member_ignores.push(quote!(<#ty as #p::Visit>::ignores(#ident, field)));
            member_differs.push(quote! {
                <#ty as #p::Differs>::differs(&self.#ident, &new.#ident, field)
            });
            member_changed.push(quote!(<#ty as #p::Visit>::changed(&self.#ident, field, new)));
            offset = quote!(#offset + #len);
            lens.push(len);
        } else {
            let spec = spec(f, &p);
            parts.push(quote!(&[#spec]));
            let at = &offset;
            let spec_ref = quote! {{
                const SPEC: &'static #p::FieldSpec =
                    &<#name as #p::Fields>::FIELDS[#at];
                SPEC
            }};
            let (value_ref, value_mut) = values(f, &p)?;
            visits.push(quote!(visitor(#spec_ref, #value_ref);));
            visits_mut.push(quote!(visitor(#spec_ref, #value_mut);));
            let id = id_of(&f.ident);
            let doc = &f.help;
            ids.push(quote! {
                #[doc = #doc]
                pub const #id: #p::FieldId<Self> = #p::FieldId::new(#spec_ref);
            });
            own_unused.push(quote! {
                if field.key == Self::#id.key {
                    return <Self as #p::Unused>::unused(self, Self::#id);
                }
            });
            if f.side == FormSide::Advanced {
                own_differs.push(quote! {
                    if field.key == Self::#id.key {
                        return self.#ident != new.#ident;
                    }
                });
            }
            offset = quote!(#offset + 1usize);
            lens.push(quote!(1usize));
        }
    }
    let bind = binding(&fields);
    let flattened: Vec<&Ident> = wire
        .iter()
        .filter(|f| f.flatten)
        .map(|f| &f.ident)
        .collect();
    let unused: Vec<&Ident> = fields.iter().filter(|f| f.skip).map(|f| &f.ident).collect();
    let changed = if own_differs.is_empty() {
        quote! {
            let _ = (field, new);
            false #(|| #member_changed)*
        }
    } else {
        quote! {
            static NEW: ::std::sync::LazyLock<#name> =
                ::std::sync::LazyLock::new(<#name as ::core::default::Default>::default);
            <Self as #p::Differs>::differs(self, new.get().unwrap_or(&NEW), field)
        }
    };

    Ok(quote! {
        /// One id per field, named after it.
        impl #name {
            #(#ids)*
        }

        impl #p::Fields for #name {
            const FIELDS: &'static [#p::FieldSpec] =
                &#p::concat::<{ 0usize #(+ #lens)* }>(&[#(#parts),*]);
        }

        impl #p::Visit for #name {
            fn visit<'a>(
                &'a self,
                visitor: &mut dyn FnMut(&'static #p::FieldSpec, #p::FieldRef<'a>),
            ) {
                let #name { #bind } = self;
                #(let _ = #unused;)*
                #(#visits)*
            }

            fn visit_mut<'a>(
                &'a mut self,
                visitor: &mut dyn FnMut(&'static #p::FieldSpec, #p::FieldMut<'a>),
            ) {
                let #name { #bind } = self;
                #(let _ = #unused;)*
                #(#visits_mut)*
            }

            fn ignores(&self, field: &#p::FieldSpec) -> bool {
                #(#own_unused)*
                let #name { #(#flattened,)* .. } = self;
                false #(|| #member_ignores)*
            }

            fn changed(&self, field: &#p::FieldSpec, new: &#p::NewValues) -> bool {
                #changed
            }
        }

        impl #p::Differs for #name {
            fn differs(&self, new: &Self, field: &#p::FieldSpec) -> bool {
                let _ = (new, field);
                #(#own_differs)*
                false #(|| #member_differs)*
            }
        }
    })
}

/// An enum whose variants each hold one value: its alternatives, the
/// fields a `OneOf` field is written under, exactly one at a time. Each
/// alternative's key is serde's `rename` or its variant's name in
/// lowercase, its kind and unit its value's `FieldType`, its label the
/// variant's name (or `label`), its help the variant's doc comment. The
/// enum is one `OneOf` field of whatever holds it: `FieldType` and
/// `Chosen` say which alternative it holds.
fn expand_alternatives(input: &DeriveInput, data: &syn::DataEnum) -> syn::Result<TokenStream2> {
    container(&input.attrs)?;
    let p = quote!(::sqyre_domain::__private);
    let mut specs = Vec::new();
    for variant in &data.variants {
        let ty = match &variant.fields {
            Fields::Unnamed(one) if one.unnamed.len() == 1 => one.unnamed[0].ty.clone(),
            _ => {
                return Err(syn::Error::new(
                    variant.ident.span(),
                    "an alternative holds exactly one value: `Variant(Type)`",
                ))
            }
        };
        let mut f = Field {
            label: label_of(&variant.ident),
            key: variant.ident.to_string().to_lowercase(),
            ident: variant.ident.clone(),
            span: ty.span(),
            ty,
            skip: false,
            flatten: false,
            with: false,
            unwritten_key: false,
            help: help_of(&variant.attrs),
            kind: None,
            output: None,
            required: false,
            needed: false,
            side: FormSide::Basic,
            section: None,
            summary: Summary::Never,
        };
        for attr in &variant.attrs {
            if attr.path().is_ident("serde") {
                serde_attr(attr, &mut f)?;
            } else if attr.path().is_ident("field") {
                field_attr(attr, &mut f)?;
            }
        }
        if f.skip {
            return Err(syn::Error::new(
                variant.ident.span(),
                "every alternative is written: `skip` does not apply",
            ));
        }
        if f.help.is_empty() {
            return Err(syn::Error::new(
                variant.ident.span(),
                format!(
                    "alternative `{}` needs a doc comment; it becomes the help text",
                    variant.ident
                ),
            ));
        }
        specs.push(spec(&f, &p));
    }
    let name = &input.ident;
    let variants: Vec<_> = data.variants.iter().map(|v| &v.ident).collect();
    let index = 0..variants.len();
    let index_mut = index.clone();
    Ok(quote! {
        impl #p::Fields for #name {
            const FIELDS: &'static [#p::FieldSpec] = &[#(#specs),*];
        }

        impl #p::FieldType for #name {
            const KIND: #p::FieldKind =
                #p::FieldKind::OneOf(<Self as #p::Fields>::FIELDS);
            fn field_ref(&self) -> #p::FieldRef<'_> {
                #p::FieldRef::OneOf(self)
            }
            fn field_mut(&mut self) -> #p::FieldMut<'_> {
                #p::FieldMut::OneOf(self)
            }
        }

        impl #p::Chosen for #name {
            fn chosen(&self) -> (&'static #p::FieldSpec, #p::FieldRef<'_>) {
                let fields = <Self as #p::Fields>::FIELDS;
                match self {
                    #(Self::#variants(value) => (&fields[#index], #p::FieldType::field_ref(value)),)*
                }
            }
            fn chosen_mut(&mut self) -> (&'static #p::FieldSpec, #p::FieldMut<'_>) {
                let fields = <Self as #p::Fields>::FIELDS;
                match self {
                    #(Self::#variants(value) => (&fields[#index_mut], #p::FieldType::field_mut(value)),)*
                }
            }
        }
    })
}

/// `a, b, c` binding every field, so a field added to the struct is bound
/// (and visited, or skipped on purpose).
fn binding(fields: &[Field]) -> TokenStream2 {
    let idents = fields.iter().map(|f| &f.ident);
    quote!(#(#idents),*)
}

fn spec(f: &Field, p: &TokenStream2) -> TokenStream2 {
    let Field {
        ty,
        span,
        key,
        label,
        help,
        required,
        needed,
        side,
        section,
        ..
    } = f;
    let kind = match (&f.kind, &f.output) {
        (Some(kind), _) => quote!({
            #[allow(unused_imports, reason = "a kind names FieldKind variants bare")]
            use #p::FieldKind::*;
            // Named, so `Bounded::BLUR` is the range type, not the variant.
            #[allow(unused_imports, reason = "a kind may name no range")]
            use #p::Bounded;
            #kind
        }),
        (None, Some(role)) => quote!(#p::FieldKind::Output(#p::BindingRole::#role)),
        (None, None) => quote_spanned!(*span=> <#ty as #p::FieldType>::KIND),
    };
    let show = match f.summary {
        Summary::Never => quote!(#p::Show::Never),
        Summary::Tree => quote!(#p::Show::Tree),
        Summary::Tip => quote!(#p::Show::Tip),
    };
    let side = match side {
        FormSide::Basic => quote!(#p::FormSide::Basic),
        FormSide::Advanced => quote!(#p::FormSide::Advanced),
        FormSide::Nowhere => quote!(#p::FormSide::Nowhere),
    };
    let section = section.as_deref().unwrap_or_default();
    let unit = unit(f, p);
    let kind = if f.unwritten_key {
        quote_spanned!(*span=> #p::FieldKind::written_under_other_keys(#kind))
    } else {
        kind
    };
    quote! {
        #p::FieldSpec {
            key: #key,
            label: #label,
            help: #help,
            kind: #kind,
            required: #required,
            needed: #needed,
            side: #side,
            section: #section,
            show: #show,
            unit: #unit,
        }
    }
}

/// `f`'s unit, from the trait its value is handed out through: names
/// have none.
fn unit(f: &Field, p: &TokenStream2) -> TokenStream2 {
    let ty = &f.ty;
    let span = f.span;
    let head = f.kind.as_ref().and_then(|kind| match kind {
        Expr::Path(path) => path.path.get_ident().map(Ident::to_string),
        Expr::Call(call) => match &*call.func {
            Expr::Path(path) => path.path.get_ident().map(Ident::to_string),
            _ => None,
        },
        _ => None,
    });
    match (head.as_deref(), &f.output) {
        (_, Some(_)) | (Some("Ref" | "Text" | "HexColor"), _) => {
            quote!(::core::option::Option::None)
        }
        (Some("Bounded"), _) => quote_spanned!(span=> <#ty as #p::AsNumber>::UNIT),
        (Some("NumberExpr" | "Value"), _) => quote_spanned!(span=> <#ty as #p::AsScalar>::UNIT),
        _ => quote_spanned!(span=> <#ty as #p::FieldType>::UNIT),
    }
}

/// The kinds a field may give itself with `kind = ..`; every other kind
/// comes from its type.
const GIVEN_KINDS: &str = "Bounded(..), Ref(..), Tags(..), Text, HexColor, NumberExpr, Value";

/// How a visit hands out `f`'s value, borrowed and mutably: from its
/// `output` or `kind` when it gives one, through the trait that kind asks
/// its type for, else from its type's `FieldType`.
fn values(f: &Field, p: &TokenStream2) -> syn::Result<(TokenStream2, TokenStream2)> {
    let v = &f.ident;
    let span = f.span;
    if let Some(role) = &f.output {
        return Ok((
            quote_spanned!(span=> #p::FieldRef::Output(#p::AsName::name_ref(#v), #p::BindingRole::#role)),
            quote_spanned!(span=> #p::FieldMut::Output(#p::AsName::name_mut(#v), #p::BindingRole::#role)),
        ));
    }
    let Some(kind) = &f.kind else {
        return Ok((
            quote_spanned!(span=> #p::FieldType::field_ref(#v)),
            quote_spanned!(span=> #p::FieldType::field_mut(#v)),
        ));
    };
    let (head, arg) = match kind {
        Expr::Path(path) => (path.path.get_ident().cloned(), None),
        Expr::Call(call) if call.args.len() == 1 => match &*call.func {
            Expr::Path(path) => (path.path.get_ident().cloned(), call.args.first()),
            _ => (None, None),
        },
        _ => (None, None),
    };
    let arg = arg.map(|arg| {
        quote!({
            #[allow(unused_imports, reason = "a range is named by its type")]
            use #p::Bounded;
            #arg
        })
    });
    let given = |what: &str| {
        syn::Error::new(
            kind.span(),
            format!(
                "`kind = {what}` comes from the field's type; a field gives one of: {GIVEN_KINDS}"
            ),
        )
    };
    let head = head.ok_or_else(|| given("this"))?;
    Ok(match (head.to_string().as_str(), arg) {
        ("Bounded", Some(range)) => (
            quote_spanned!(span=> #p::FieldRef::Bounded(#p::AsNumber::number_ref(#v), #range)),
            quote_spanned!(span=> #p::FieldMut::Bounded(#p::AsNumber::number_mut(#v), #range)),
        ),
        ("Ref", Some(entity)) => (
            quote_spanned!(span=> #p::FieldRef::Ref(#p::AsName::name_ref(#v), #entity)),
            quote_spanned!(span=> #p::FieldMut::Ref(#p::AsName::name_mut(#v), #entity)),
        ),
        ("Tags", Some(_)) => (
            quote_spanned!(span=> #p::FieldType::field_ref(#v)),
            quote_spanned!(span=> #p::FieldType::field_mut(#v)),
        ),
        ("Text", None) => (
            quote_spanned!(span=> #p::AsText::text_ref(#v)),
            quote_spanned!(span=> #p::AsText::text_mut(#v)),
        ),
        ("HexColor", None) => (
            quote_spanned!(span=> #p::FieldRef::HexColor(#v)),
            quote_spanned!(span=> #p::FieldMut::HexColor(#v)),
        ),
        ("NumberExpr", None) => (
            quote_spanned!(span=> #p::FieldRef::NumberExpr(#p::AsScalar::scalar_ref(#v))),
            quote_spanned!(span=> #p::FieldMut::NumberExpr(#p::AsScalar::scalar_mut(#v))),
        ),
        ("Value", None) => (
            quote_spanned!(span=> #p::FieldRef::Value(#p::AsScalar::scalar_ref(#v))),
            quote_spanned!(span=> #p::FieldMut::Value(#p::AsScalar::scalar_mut(#v))),
        ),
        (other, _) => return Err(given(other)),
    })
}

fn container(attrs: &[Attribute]) -> syn::Result<Container> {
    let mut out = Container { default: false };
    for attr in attrs.iter().filter(|a| a.path().is_ident("serde")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("default") {
                out.default = true;
            }
            skip_value(&meta)
        })?;
    }
    match attrs.iter().find(|a| a.path().is_ident("field")) {
        Some(attr) => Err(syn::Error::new(
            attr.span(),
            "`#[field(...)]` goes on a field, not on the struct",
        )),
        None => Ok(out),
    }
}

/// Consumes `= value` or `(...)` after a serde key this derive ignores.
fn skip_value(meta: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<()> {
    if meta.input.peek(syn::Token![=]) {
        meta.value()?.parse::<Expr>()?;
    } else if meta.input.peek(syn::token::Paren) {
        meta.parse_nested_meta(|inner| skip_value(&inner))?;
    }
    Ok(())
}

fn field(f: &syn::Field, container: &Container) -> syn::Result<Field> {
    let ident = f.ident.clone().expect("named field");
    let mut out = Field {
        label: label_of(&ident),
        key: ident.to_string(),
        ident,
        ty: f.ty.clone(),
        span: f.ty.span(),
        skip: false,
        flatten: false,
        with: false,
        unwritten_key: false,
        help: String::new(),
        kind: None,
        output: None,
        required: !container.default,
        needed: false,
        side: FormSide::Basic,
        section: None,
        summary: Summary::Never,
    };
    for attr in &f.attrs {
        if attr.path().is_ident("serde") {
            serde_attr(attr, &mut out)?;
        } else if attr.path().is_ident("field") {
            field_attr(attr, &mut out)?;
        }
    }
    // Flattened with its own wire form, it is one field written under
    // keys other than its own (a OneOf's or a Toggle's).
    out.unwritten_key = out.flatten && out.with;
    out.flatten &= !out.with;
    if out.skip || out.flatten {
        return Ok(out);
    }
    out.help = help_of(&f.attrs);
    if out.help.is_empty() {
        return Err(syn::Error::new(
            out.ident.span(),
            format!(
                "field `{}` needs a doc comment; it becomes the help text",
                out.ident
            ),
        ));
    }
    Ok(out)
}

fn serde_attr(attr: &Attribute, out: &mut Field) -> syn::Result<()> {
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("rename") {
            if meta.input.peek(syn::Token![=]) {
                out.key = meta.value()?.parse::<LitStr>()?.value();
                return Ok(());
            }
            return Err(meta.error("`#[derive(Fields)]` reads one wire key: use `rename = \"…\"`"));
        }
        if meta.path.is_ident("default") {
            out.required = false;
        } else if meta.path.is_ident("flatten") {
            out.flatten = true;
        } else if meta.path.is_ident("with") {
            out.with = true;
        } else if meta.path.is_ident("skip") {
            out.skip = true;
        }
        skip_value(&meta)
    })
}

fn field_attr(attr: &Attribute, out: &mut Field) -> syn::Result<()> {
    attr.parse_nested_meta(|meta| {
        let Some(name) = meta.path.get_ident().map(Ident::to_string) else {
            return Err(meta.error(format!(
                "unknown `field` attribute; expected one of: {}",
                FIELD_ATTRIBUTES.join(", ")
            )));
        };
        match name.as_str() {
            "kind" => out.kind = Some(meta.value()?.parse()?),
            "output" => out.output = Some(meta.value()?.parse()?),
            "label" => out.label = meta.value()?.parse::<LitStr>()?.value(),
            "advanced" => out.side = FormSide::Advanced,
            "not_in_form" => out.side = FormSide::Nowhere,
            "section" => out.section = Some(meta.value()?.parse::<LitStr>()?.value()),
            "place" => {
                return Err(meta.error(
                    "`place` is #[derive(View)]'s; a saved field shows by its type, not by place",
                ))
            }
            "needed" => out.needed = true,
            "skip" => out.skip = true,
            "summary" => {
                let place: Ident = meta.value()?.parse()?;
                out.summary = match place.to_string().as_str() {
                    "tree" => Summary::Tree,
                    "tip" => Summary::Tip,
                    _ => {
                        return Err(syn::Error::new(
                            place.span(),
                            "`summary` is `tree` (tree pill and tip) or `tip` (tip only)",
                        ))
                    }
                };
            }
            other => {
                return Err(meta.error(format!(
                    "unknown `field` attribute `{other}`; expected one of: {}",
                    FIELD_ATTRIBUTES.join(", ")
                )))
            }
        }
        if out.kind.is_some() && out.output.is_some() {
            return Err(meta.error("a field takes `kind` or `output`, not both"));
        }
        Ok(())
    })
}

/// The doc comment's lines, trimmed and joined with spaces.
fn help_of(attrs: &[Attribute]) -> String {
    attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .filter_map(|a| match &a.meta {
            syn::Meta::NameValue(nv) => match &nv.value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(s),
                    ..
                }) => Some(s.value()),
                _ => None,
            },
            _ => None,
        })
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `variable_name` → `VARIABLE_NAME`, the field's id constant.
fn id_of(ident: &Ident) -> Ident {
    let name = ident.to_string();
    let name = name.strip_prefix("r#").unwrap_or(&name);
    Ident::new(&name.to_uppercase(), ident.span())
}

/// `variable_name` → "Variable name".
fn label_of(ident: &Ident) -> String {
    let words = ident.to_string().replace('_', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::format_ident;

    #[test]
    fn labels_come_from_field_names() {
        assert_eq!(label_of(&format_ident!("variable_name")), "Variable name");
        assert_eq!(label_of(&format_ident!("kind")), "Kind");
    }

    #[test]
    fn ids_are_field_names_in_capitals() {
        assert_eq!(id_of(&format_ident!("max_iterations")), "MAX_ITERATIONS");
        assert_eq!(id_of(&format_ident!("r#type")), "TYPE");
    }
}
