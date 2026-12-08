// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

use crate::widget::{collect_idents, modify_draw, widget_as_node};
use crate::widget_args::member;
use impl_tools_lib::SimplePath;
use impl_tools_lib::fields::{Fields, FieldsNamed, FieldsUnnamed};
use impl_tools_lib::scope::{Scope, ScopeAttr, ScopeItem};
use proc_macro_error3::emit_error;
use proc_macro2::Span;
use quote::{ToTokens, quote};
use syn::ImplItem::{self, Verbatim};
use syn::parse::{Error, Parse, ParseStream, Result};
use syn::spanned::Spanned;
use syn::{FnArg, Ident, MacroDelimiter, Meta, Pat, parse_quote, parse2};

#[allow(non_camel_case_types)]
mod kw {
    syn::custom_keyword!(Data);
}

#[derive(Debug, Default)]
struct DeriveArgs {}

impl Parse for DeriveArgs {
    fn parse(_: ParseStream) -> Result<Self> {
        Ok(DeriveArgs {})
    }
}

pub struct AttrDeriveWidget;
impl ScopeAttr for AttrDeriveWidget {
    fn path(&self) -> SimplePath {
        SimplePath::new(&["derive_widget"])
    }

    fn apply(&self, attr: syn::Attribute, scope: &mut Scope) -> Result<()> {
        let span = attr.span();
        let args = match &attr.meta {
            Meta::Path(_) => DeriveArgs::default(),
            _ => attr.parse_args()?,
        };
        derive_widget(span, args, scope)
    }
}

/// Custom widget definition
///
/// This macro may inject impls and inject items into existing impls.
/// It may also inject code into existing methods such that the only observable
/// behaviour is a panic.
fn derive_widget(attr_span: Span, _: DeriveArgs, scope: &mut Scope) -> Result<()> {
    let mut data_ty = None;
    let mut data_binding: Option<syn::Expr> = None;
    let mut inner = None;
    let mut inferred_data_ty = None;

    scope.expand_impl_self();
    let name = &scope.ident;

    let mut layout_impl = None;
    let mut tile_impl = None;
    let mut events_impl = None;
    let mut widget_impl = None;

    for (index, impl_) in scope.impls.iter().enumerate() {
        if let Some((ref path, _)) = impl_.trait_ {
            if *path == parse_quote! { ::kas::Layout }
                || *path == parse_quote! { kas::Layout }
                || *path == parse_quote! { Layout }
            {
                if layout_impl.is_none() {
                    layout_impl = Some(index);
                }
            } else if *path == parse_quote! { ::kas::Tile }
                || *path == parse_quote! { kas::Tile }
                || *path == parse_quote! { Tile }
            {
                if tile_impl.is_none() {
                    tile_impl = Some(index);
                }
            } else if *path == parse_quote! { ::kas::Events }
                || *path == parse_quote! { kas::Events }
                || *path == parse_quote! { Events }
            {
                if events_impl.is_none() {
                    events_impl = Some(index);
                }
            } else if *path == parse_quote! { ::kas::Widget }
                || *path == parse_quote! { kas::Widget }
                || *path == parse_quote! { Widget }
            {
                if widget_impl.is_none() {
                    widget_impl = Some(index);
                }

                if data_ty.is_none() {
                    for item in &impl_.items {
                        if let syn::ImplItem::Type(ty_item) = item {
                            if ty_item.ident == "Data" {
                                data_ty = Some(ty_item.ty.clone());
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    // Note: these are spans of any method incompatible with the named Widget method
    let mut configure_span = None;
    let mut update_span = None;
    let mut call_events_configure = None;
    let mut call_events_post_configure = None;
    let mut call_events_update = None;
    if let Some(index) = events_impl
        && let Some(syn::ItemImpl {
            attrs,
            modifiers,
            unsafety,
            impl_token,
            generics,
            trait_,
            self_ty,
            brace_token,
            items,
        }) = scope.impls.get_mut(index)
    {
        // Explicitly ignore some fields and test others:
        let _ = (attrs, generics, self_ty, brace_token);
        let mut any_error = false;
        if let Some(span) = modifiers
            .defaultness
            .map(|tok| tok.span)
            .or_else(|| modifiers.polarity.map(|tok| tok.span))
            .or_else(|| (*modifiers != Default::default()).then_some(impl_token.span))
            .or_else(|| unsafety.map(|tok| tok.span))
        {
            any_error = true;
            emit_error!(
                span,
                "not supported: #[widget_derive] does not support modifiers on Events trait impl"
            );
        }

        // Rename supported items:
        for item in items.iter_mut() {
            match item {
                syn::ImplItem::Fn(item) if item.vis != syn::Visibility::Inherited => {
                    any_error = true;
                }
                syn::ImplItem::Fn(item) if item.sig.ident == "configure" => {
                    let ident = Ident::new("_events_configure", item.sig.ident.span());
                    configure_span = Some(ident.span());
                    call_events_configure = Some(quote! { self.#ident(cx); });
                    item.sig.ident = ident;
                }
                syn::ImplItem::Fn(item) if item.sig.ident == "post_configure" => {
                    let ident = Ident::new("_events_post_configure", item.sig.ident.span());
                    configure_span = Some(ident.span());
                    call_events_post_configure = Some(quote! { self.#ident(cx); });
                    item.sig.ident = ident;
                }
                syn::ImplItem::Fn(item) if item.sig.ident == "update" => {
                    let ident = Ident::new("_events_update", item.sig.ident.span());
                    configure_span = Some(ident.span());
                    update_span = Some(ident.span());
                    call_events_update = Some(quote! { self.#ident(cx, data); });
                    item.sig.ident = ident;
                }
                item => {
                    any_error = true;
                    emit_error!(
                        item,
                        "not supported: #[widget_derive] can only emulate the functionality of a subset of Events items",
                    );
                }
            }
        }

        if !any_error {
            // Remove "for trait" (make inherent):
            *trait_ = None;

            // Ensure trait Events is not reported as unused:
            scope
                .generated
                .push(parse_quote! {fn _use_trait_events(_: &impl Events) {}});
        }
    }

    let fields = match &mut scope.item {
        ScopeItem::Struct { token, fields } => match fields {
            Fields::Named(FieldsNamed { fields, .. }) => fields,
            Fields::Unnamed(FieldsUnnamed { fields, .. }) => fields,
            Fields::Unit => {
                let span = scope
                    .semi
                    .map(|semi| semi.span())
                    .and_then(|span| token.span().join(span))
                    .unwrap_or_else(Span::call_site);
                return Err(Error::new(span, "expected struct, not unit struct"));
            }
        },
        item => {
            return Err(syn::Error::new(item.token_span(), "expected struct"));
        }
    };

    for (i, field) in fields.iter_mut().enumerate() {
        let mut other_attrs = Vec::with_capacity(field.attrs.len());
        for attr in field.attrs.drain(..) {
            if *attr.path() == parse_quote! { widget } {
                if inner.is_some() {
                    emit_error!(
                        attr,
                        "`#[derive_widget]` expects `#[widget]` on only one field"
                    );
                    continue;
                }
                inner = Some(member(i, field.ident.clone()));

                match attr.meta {
                    Meta::Path(_) => {
                        if data_ty.is_none() {
                            let ty = &field.ty;
                            inferred_data_ty = Some(parse_quote! { <#ty as ::kas::Widget>::Data });
                        }
                    }
                    Meta::List(list) if matches!(&list.delimiter, MacroDelimiter::Paren(_)) => {
                        data_binding = Some(parse2(list.tokens)?);
                    }
                    Meta::List(list) => {
                        let span = list.delimiter.span().join();
                        return Err(Error::new(span, "expected `#[widget]` or `#[widget(..)]`"));
                    }
                    Meta::NameValue(nv) => {
                        data_binding = Some(nv.value);
                    }
                };
            } else {
                other_attrs.push(attr);
            }
        }
        field.attrs = other_attrs;
    }

    let inner = if let Some(ident) = inner {
        ident
    } else {
        return Err(Error::new(attr_span, "expected `#[widget]` on inner field"));
    };
    if data_ty.is_none()
        && let Some(ref binding) = data_binding
    {
        return Err(Error::new(
            binding.span(),
            "Data mapping without specification of type `Widget::Data`",
        ));
    }
    let data_ty = data_ty
        .or(inferred_data_ty)
        .expect("widget_derive: have data_ty");

    let (impl_generics, ty_generics, where_clause) = scope.generics.split_for_impl();
    let impl_generics = impl_generics.to_token_stream();
    let impl_target = quote! { #name #ty_generics #where_clause };
    let widget_name = name.to_string();

    let required_tile_methods = quote! {
        #[inline]
        fn core(&self) -> &impl ::kas::WidgetCore
        where
            Self: Sized,
        {
            self.#inner.core()
        }

        #[inline]
        fn core_mut(&mut self) -> &mut impl ::kas::WidgetCore
        where
            Self: Sized,
        {
            self.#inner.core_mut()
        }

        #[inline]
        fn as_tile(&self) -> &dyn ::kas::Tile {
            self
        }
        #[inline]
        fn status(&self) -> ::kas::WidgetStatus {
            self.#inner.status()
        }
        #[inline]
        fn id_ref(&self) -> &::kas::Id {
            self.#inner.id_ref()
        }
        #[inline]
        fn id(&self) -> ::kas::Id {
            self.#inner.id()
        }

        #[inline]
        fn identify(&self) -> ::kas::util::IdentifyWidget<'_> {
            ::kas::util::IdentifyWidget::wrapping(#widget_name, self.#inner.as_tile())
        }

        #[inline]
        fn child_indices(&self) -> ::kas::ChildIndices {
            self.#inner.child_indices()
        }
        #[inline]
        fn get_child(&self, index: usize) -> Option<&dyn ::kas::Tile> {
            self.#inner.get_child(index)
        }
        #[inline]
        fn find_child_index(&self, id: &::kas::Id) -> Option<usize> {
            self.#inner.find_child_index(id)
        }

        #[inline]
        fn translation(&self, index: usize) -> ::kas::geom::Offset {
            self.#inner.translation(index)
        }
    };

    let fn_rect = quote! {
        #[inline]
        fn rect(&self) -> ::kas::geom::Rect {
            self.#inner.rect()
        }
    };
    let fn_size_rules = quote! {
        #[inline]
        fn size_rules(&mut self,
            cx: &::kas::theme::SizeCx,
            axis: ::kas::layout::AxisInfo,
        ) -> ::kas::layout::SizeRules {
            self.#inner.size_rules(cx, axis)
        }
    };
    let fn_set_rect = quote! {
        #[inline]
        fn set_rect(
            &mut self,
            cx: &mut ::kas::theme::SizeCx,
            rect: ::kas::geom::Rect,
            hints: ::kas::layout::AlignHints,
        ) {
            self.#inner.set_rect(cx, rect, hints);
        }
    };
    let fn_draw = quote! {
        #[inline]
        fn draw(&self, draw: ::kas::theme::DrawCx) {
            self.#inner.draw(draw);
        }
    };

    if let Some(index) = layout_impl {
        let layout_impl = &mut scope.impls[index];
        let item_idents = collect_idents(layout_impl);
        let has_item = |name| item_idents.iter().any(|(_, ident)| ident == name);

        if !has_item("rect") {
            layout_impl.items.push(Verbatim(fn_rect));
        }

        if let Some((index, _)) = item_idents.iter().find(|(_, ident)| *ident == "size_rules") {
            if let ImplItem::Fn(f) = &mut layout_impl.items[*index] {
                if let Some(FnArg::Typed(arg)) = f.sig.inputs.iter().nth(2) {
                    if let Pat::Ident(ref pat_ident) = *arg.pat {
                        let axis = &pat_ident.ident;
                        f.block.stmts.insert(0, parse_quote! {
                            ::kas::WidgetCore::update_status_size_rules(::kas::Tile::core_mut(self), #axis);
                        });
                    } else {
                        emit_error!(
                            arg.pat,
                            "hidden shenanigans require this parameter to have a name; suggestion: `_axis`"
                        );
                    }
                }
            }
        } else {
            layout_impl.items.push(Verbatim(fn_size_rules));
        }

        if let Some((index, _)) = item_idents.iter().find(|(_, ident)| *ident == "set_rect") {
            if let ImplItem::Fn(f) = &mut layout_impl.items[*index] {
                f.block.stmts.insert(0, parse_quote! {
                    ::kas::WidgetCore::require_status_size_rules(::kas::Tile::core(self));
                });
                f.block.stmts.push(parse_quote! {
                    ::kas::WidgetCore::set_status_set_rect(::kas::Tile::core_mut(self));
                });
            }
        } else {
            layout_impl.items.push(Verbatim(fn_set_rect));
        }

        if let Some((index, _)) = item_idents.iter().find(|(_, ident)| *ident == "draw") {
            if let ImplItem::Fn(f) = &mut layout_impl.items[*index] {
                modify_draw(f, &parse_quote! { ::kas::Tile::core(self) });
            }
        } else {
            layout_impl.items.push(Verbatim(fn_draw));
        }
    } else {
        scope.generated.push(quote! {
            impl #impl_generics ::kas::Layout for #impl_target {
                #fn_rect
                #fn_size_rules
                #fn_set_rect
                #fn_draw
            }
        });
    }

    let fn_navigable = quote! {
        #[inline]
        fn navigable(&self) -> bool {
            self.#inner.navigable()
        }
    };
    let fn_tooltip = quote! {
        #[inline]
        fn tooltip(&self) -> Option<&str> {
            self.#inner.tooltip()
        }
    };

    let fn_role = quote! {
        #[inline]
        fn role(&self, cx: &mut dyn ::kas::RoleCx) -> ::kas::Role<'_> {
            self.#inner.role(cx)
        }
    };
    let fn_role_child_properties = quote! {
        #[inline]
        fn role_child_properties(&self, cx: &mut dyn ::kas::RoleCx, index: usize) {
            self.#inner.role_child_properties(cx, index);
        }
    };

    let fn_try_probe = quote! {
        #[inline]
        fn try_probe(&self, coord: ::kas::geom::Coord) -> Option<::kas::Id> {
            self.#inner.try_probe(coord)
        }
    };

    let fn_nav_next = quote! {
        #[inline]
        fn nav_next(&self, reverse: bool, from: Option<usize>) -> Option<usize> {
            self.#inner.nav_next(reverse, from)
        }
    };
    let fn_hidden_nav_next = quote! {
        fn _nav_next(
            &self,
            cx: &::kas::event::EventState,
            focus: Option<&::kas::Id>,
            advance: ::kas::event::NavAdvance,
        ) -> Option<::kas::Id> {
            self.#inner._nav_next(cx, focus, advance)
        }
    };

    if let Some(index) = tile_impl {
        let tile_impl = &mut scope.impls[index];
        let item_idents = collect_idents(tile_impl);
        let has_item = |name| item_idents.iter().any(|(_, ident)| ident == name);

        tile_impl.items.push(Verbatim(required_tile_methods));

        if !has_item("navigable") {
            tile_impl.items.push(Verbatim(fn_navigable));
        }

        if !has_item("tooltip") {
            tile_impl.items.push(Verbatim(fn_tooltip));
        }

        if !has_item("role") {
            tile_impl.items.push(Verbatim(fn_role));
        }

        if !has_item("role_child_properties") {
            tile_impl.items.push(Verbatim(fn_role_child_properties));
        }

        if let Some((index, _)) = item_idents.iter().find(|(_, ident)| *ident == "try_probe") {
            if let ImplItem::Fn(f) = &mut tile_impl.items[*index] {
                f.block.stmts.insert(0, parse_quote! {
                    ::kas::WidgetCore::require_status_set_rect(::kas::Tile::core(self));
                });
            }
        } else {
            tile_impl.items.push(Verbatim(fn_try_probe));
        }

        if !has_item("nav_next") {
            tile_impl.items.push(Verbatim(fn_nav_next));
        }
        if !has_item("_nav_next") {
            tile_impl.items.push(Verbatim(fn_hidden_nav_next));
        }
    } else {
        scope.generated.push(quote! {
            impl #impl_generics ::kas::Tile for #impl_target {
                #required_tile_methods
                #fn_navigable
                #fn_tooltip
                #fn_role
                #fn_role_child_properties
                #fn_try_probe
                #fn_nav_next
                #fn_hidden_nav_next
            }
        });
    }

    let map_data = if let Some(ref expr) = data_binding {
        quote! { let data = #expr; }
    } else {
        quote! {}
    };

    // Widget methods are derived. Cost: cannot override any Events methods or translation().
    let fn_as_node = widget_as_node();
    let fn_child_node = quote! {
        #[inline]
        fn child_node<'__n>(
            &'__n mut self,
            data: &'__n Self::Data,
            index: usize,
        ) -> Option<::kas::Node<'__n>> {
            #map_data
            self.#inner.child_node(data, index)
        }
    };
    let fn_configure = quote! {
        fn _configure(
            &mut self,
            cx: &mut ::kas::event::ConfigCx,
            data: &Self::Data,
            id: ::kas::Id,
        ) {
            #map_data
            #call_events_configure
            #call_events_update
            self.#inner._configure(cx, data, id);
            #call_events_post_configure
        }
    };
    let fn_update = quote! {
        fn _update(
            &mut self,
            cx: &mut ::kas::event::ConfigCx,
            data: &Self::Data,
        ) {
            #map_data
            #call_events_update
            self.#inner._update(cx, data);
        }
    };
    let fn_send = quote! {
        fn _send(
            &mut self,
            cx: &mut ::kas::event::EventCx,
            data: &Self::Data,
            id: ::kas::Id,
            event: ::kas::event::Event,
        ) -> ::kas::event::IsUsed {
            #map_data
            self.#inner._send(cx, data, id, event)
        }
    };
    let fn_replay = quote! {
        fn _replay(
            &mut self,
            cx: &mut ::kas::event::EventCx,
            data: &Self::Data,
            id: ::kas::Id,
        ) {
            #map_data
            self.#inner._replay(cx, data, id);
        }
    };

    if let Some(index) = widget_impl {
        let widget_impl = &mut scope.impls[index];
        let item_idents = collect_idents(widget_impl);
        let has_item = |name| item_idents.iter().any(|(_, ident)| ident == name);

        if !has_item("Data") {
            widget_impl
                .items
                .push(Verbatim(quote! { type Data = #data_ty; }));
        }

        widget_impl.items.push(Verbatim(fn_as_node));
        widget_impl.items.push(Verbatim(fn_child_node));

        if !has_item("_configure") {
            widget_impl.items.push(Verbatim(fn_configure));
        } else if let Some(span) = configure_span {
            emit_error!(span, "incompatible with fn Widget::_configure");
        }

        if !has_item("_update") {
            widget_impl.items.push(Verbatim(fn_update));
        } else if let Some(span) = update_span {
            emit_error!(
                span,
                "fn Events::update is incompatible with fn Widget::_update"
            );
        }

        if !has_item("_send") {
            widget_impl.items.push(Verbatim(fn_send));
        }

        if !has_item("_replay") {
            widget_impl.items.push(Verbatim(fn_replay));
        }
    } else {
        scope.generated.push(quote! {
            impl #impl_generics ::kas::Widget for #impl_target {
                type Data = #data_ty;
                #fn_as_node
                #fn_child_node
                #fn_configure
                #fn_update
                #fn_send
                #fn_replay
            }
        });
    }

    if let Ok(val) = std::env::var("KAS_DEBUG_WIDGET") {
        if name == val.as_str() {
            println!("{}", scope.to_token_stream());
        }
    }
    Ok(())
}
