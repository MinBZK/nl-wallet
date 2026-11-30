// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'issuance.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$DisclosureBasedIssuanceResult {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is DisclosureBasedIssuanceResult);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'DisclosureBasedIssuanceResult()';
}


}

/// @nodoc
class $DisclosureBasedIssuanceResultCopyWith<$Res>  {
$DisclosureBasedIssuanceResultCopyWith(DisclosureBasedIssuanceResult _, $Res Function(DisclosureBasedIssuanceResult) __);
}


/// Adds pattern-matching-related methods to [DisclosureBasedIssuanceResult].
extension DisclosureBasedIssuanceResultPatterns on DisclosureBasedIssuanceResult {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( DisclosureBasedIssuanceResult_NoIssuableAttestations value)?  noIssuableAttestations,TResult Function( DisclosureBasedIssuanceResult_Previews value)?  previews,TResult Function( DisclosureBasedIssuanceResult_IssuedForReview value)?  issuedForReview,required TResult orElse(),}){
final _that = this;
switch (_that) {
case DisclosureBasedIssuanceResult_NoIssuableAttestations() when noIssuableAttestations != null:
return noIssuableAttestations(_that);case DisclosureBasedIssuanceResult_Previews() when previews != null:
return previews(_that);case DisclosureBasedIssuanceResult_IssuedForReview() when issuedForReview != null:
return issuedForReview(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( DisclosureBasedIssuanceResult_NoIssuableAttestations value)  noIssuableAttestations,required TResult Function( DisclosureBasedIssuanceResult_Previews value)  previews,required TResult Function( DisclosureBasedIssuanceResult_IssuedForReview value)  issuedForReview,}){
final _that = this;
switch (_that) {
case DisclosureBasedIssuanceResult_NoIssuableAttestations():
return noIssuableAttestations(_that);case DisclosureBasedIssuanceResult_Previews():
return previews(_that);case DisclosureBasedIssuanceResult_IssuedForReview():
return issuedForReview(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( DisclosureBasedIssuanceResult_NoIssuableAttestations value)?  noIssuableAttestations,TResult? Function( DisclosureBasedIssuanceResult_Previews value)?  previews,TResult? Function( DisclosureBasedIssuanceResult_IssuedForReview value)?  issuedForReview,}){
final _that = this;
switch (_that) {
case DisclosureBasedIssuanceResult_NoIssuableAttestations() when noIssuableAttestations != null:
return noIssuableAttestations(_that);case DisclosureBasedIssuanceResult_Previews() when previews != null:
return previews(_that);case DisclosureBasedIssuanceResult_IssuedForReview() when issuedForReview != null:
return issuedForReview(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function()?  noIssuableAttestations,TResult Function( List<AttestationPresentation> field0)?  previews,TResult Function( List<AttestationPresentation> field0)?  issuedForReview,required TResult orElse(),}) {final _that = this;
switch (_that) {
case DisclosureBasedIssuanceResult_NoIssuableAttestations() when noIssuableAttestations != null:
return noIssuableAttestations();case DisclosureBasedIssuanceResult_Previews() when previews != null:
return previews(_that.field0);case DisclosureBasedIssuanceResult_IssuedForReview() when issuedForReview != null:
return issuedForReview(_that.field0);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function()  noIssuableAttestations,required TResult Function( List<AttestationPresentation> field0)  previews,required TResult Function( List<AttestationPresentation> field0)  issuedForReview,}) {final _that = this;
switch (_that) {
case DisclosureBasedIssuanceResult_NoIssuableAttestations():
return noIssuableAttestations();case DisclosureBasedIssuanceResult_Previews():
return previews(_that.field0);case DisclosureBasedIssuanceResult_IssuedForReview():
return issuedForReview(_that.field0);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function()?  noIssuableAttestations,TResult? Function( List<AttestationPresentation> field0)?  previews,TResult? Function( List<AttestationPresentation> field0)?  issuedForReview,}) {final _that = this;
switch (_that) {
case DisclosureBasedIssuanceResult_NoIssuableAttestations() when noIssuableAttestations != null:
return noIssuableAttestations();case DisclosureBasedIssuanceResult_Previews() when previews != null:
return previews(_that.field0);case DisclosureBasedIssuanceResult_IssuedForReview() when issuedForReview != null:
return issuedForReview(_that.field0);case _:
  return null;

}
}

}

/// @nodoc


class DisclosureBasedIssuanceResult_NoIssuableAttestations extends DisclosureBasedIssuanceResult {
  const DisclosureBasedIssuanceResult_NoIssuableAttestations(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is DisclosureBasedIssuanceResult_NoIssuableAttestations);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'DisclosureBasedIssuanceResult.noIssuableAttestations()';
}


}




/// @nodoc


class DisclosureBasedIssuanceResult_Previews extends DisclosureBasedIssuanceResult {
  const DisclosureBasedIssuanceResult_Previews( List<AttestationPresentation> field0): _field0 = field0,super._();
  

 final  List<AttestationPresentation> _field0;
 List<AttestationPresentation> get field0 {
  if (_field0 is EqualUnmodifiableListView) return _field0;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_field0);
}


/// Create a copy of DisclosureBasedIssuanceResult
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DisclosureBasedIssuanceResult_PreviewsCopyWith<DisclosureBasedIssuanceResult_Previews> get copyWith => _$DisclosureBasedIssuanceResult_PreviewsCopyWithImpl<DisclosureBasedIssuanceResult_Previews>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is DisclosureBasedIssuanceResult_Previews&&const DeepCollectionEquality().equals(other.field0, _field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_field0));
}

@override
String toString() {
    return 'DisclosureBasedIssuanceResult.previews(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $DisclosureBasedIssuanceResult_PreviewsCopyWith<$Res> implements $DisclosureBasedIssuanceResultCopyWith<$Res> {
  factory $DisclosureBasedIssuanceResult_PreviewsCopyWith(DisclosureBasedIssuanceResult_Previews value, $Res Function(DisclosureBasedIssuanceResult_Previews) _then) = _$DisclosureBasedIssuanceResult_PreviewsCopyWithImpl;
@useResult
$Res call({
 List<AttestationPresentation> field0
});




}
/// @nodoc
class _$DisclosureBasedIssuanceResult_PreviewsCopyWithImpl<$Res>
    implements $DisclosureBasedIssuanceResult_PreviewsCopyWith<$Res> {
  _$DisclosureBasedIssuanceResult_PreviewsCopyWithImpl(this._self, this._then);

  final DisclosureBasedIssuanceResult_Previews _self;
  final $Res Function(DisclosureBasedIssuanceResult_Previews) _then;

/// Create a copy of DisclosureBasedIssuanceResult
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(DisclosureBasedIssuanceResult_Previews(
null == field0 ? _self._field0 : field0 // ignore: cast_nullable_to_non_nullable
as List<AttestationPresentation>,
  ));
}


}

/// @nodoc


class DisclosureBasedIssuanceResult_IssuedForReview extends DisclosureBasedIssuanceResult {
  const DisclosureBasedIssuanceResult_IssuedForReview( List<AttestationPresentation> field0): _field0 = field0,super._();
  

 final  List<AttestationPresentation> _field0;
 List<AttestationPresentation> get field0 {
  if (_field0 is EqualUnmodifiableListView) return _field0;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_field0);
}


/// Create a copy of DisclosureBasedIssuanceResult
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DisclosureBasedIssuanceResult_IssuedForReviewCopyWith<DisclosureBasedIssuanceResult_IssuedForReview> get copyWith => _$DisclosureBasedIssuanceResult_IssuedForReviewCopyWithImpl<DisclosureBasedIssuanceResult_IssuedForReview>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is DisclosureBasedIssuanceResult_IssuedForReview&&const DeepCollectionEquality().equals(other.field0, _field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_field0));
}

@override
String toString() {
    return 'DisclosureBasedIssuanceResult.issuedForReview(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $DisclosureBasedIssuanceResult_IssuedForReviewCopyWith<$Res> implements $DisclosureBasedIssuanceResultCopyWith<$Res> {
  factory $DisclosureBasedIssuanceResult_IssuedForReviewCopyWith(DisclosureBasedIssuanceResult_IssuedForReview value, $Res Function(DisclosureBasedIssuanceResult_IssuedForReview) _then) = _$DisclosureBasedIssuanceResult_IssuedForReviewCopyWithImpl;
@useResult
$Res call({
 List<AttestationPresentation> field0
});




}
/// @nodoc
class _$DisclosureBasedIssuanceResult_IssuedForReviewCopyWithImpl<$Res>
    implements $DisclosureBasedIssuanceResult_IssuedForReviewCopyWith<$Res> {
  _$DisclosureBasedIssuanceResult_IssuedForReviewCopyWithImpl(this._self, this._then);

  final DisclosureBasedIssuanceResult_IssuedForReview _self;
  final $Res Function(DisclosureBasedIssuanceResult_IssuedForReview) _then;

/// Create a copy of DisclosureBasedIssuanceResult
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(DisclosureBasedIssuanceResult_IssuedForReview(
null == field0 ? _self._field0 : field0 // ignore: cast_nullable_to_non_nullable
as List<AttestationPresentation>,
  ));
}


}

/// @nodoc
mixin _$IssuanceStartResult {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is IssuanceStartResult);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'IssuanceStartResult()';
}


}

/// @nodoc
class $IssuanceStartResultCopyWith<$Res>  {
$IssuanceStartResultCopyWith(IssuanceStartResult _, $Res Function(IssuanceStartResult) __);
}


/// Adds pattern-matching-related methods to [IssuanceStartResult].
extension IssuanceStartResultPatterns on IssuanceStartResult {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( IssuanceStartResult_AuthorizationUrl value)?  authorizationUrl,TResult Function( IssuanceStartResult_Previews value)?  previews,TResult Function( IssuanceStartResult_NoPreviews value)?  noPreviews,required TResult orElse(),}){
final _that = this;
switch (_that) {
case IssuanceStartResult_AuthorizationUrl() when authorizationUrl != null:
return authorizationUrl(_that);case IssuanceStartResult_Previews() when previews != null:
return previews(_that);case IssuanceStartResult_NoPreviews() when noPreviews != null:
return noPreviews(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( IssuanceStartResult_AuthorizationUrl value)  authorizationUrl,required TResult Function( IssuanceStartResult_Previews value)  previews,required TResult Function( IssuanceStartResult_NoPreviews value)  noPreviews,}){
final _that = this;
switch (_that) {
case IssuanceStartResult_AuthorizationUrl():
return authorizationUrl(_that);case IssuanceStartResult_Previews():
return previews(_that);case IssuanceStartResult_NoPreviews():
return noPreviews(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( IssuanceStartResult_AuthorizationUrl value)?  authorizationUrl,TResult? Function( IssuanceStartResult_Previews value)?  previews,TResult? Function( IssuanceStartResult_NoPreviews value)?  noPreviews,}){
final _that = this;
switch (_that) {
case IssuanceStartResult_AuthorizationUrl() when authorizationUrl != null:
return authorizationUrl(_that);case IssuanceStartResult_Previews() when previews != null:
return previews(_that);case IssuanceStartResult_NoPreviews() when noPreviews != null:
return noPreviews(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( String field0)?  authorizationUrl,TResult Function( List<AttestationPresentation> field0)?  previews,TResult Function( Organization issuer)?  noPreviews,required TResult orElse(),}) {final _that = this;
switch (_that) {
case IssuanceStartResult_AuthorizationUrl() when authorizationUrl != null:
return authorizationUrl(_that.field0);case IssuanceStartResult_Previews() when previews != null:
return previews(_that.field0);case IssuanceStartResult_NoPreviews() when noPreviews != null:
return noPreviews(_that.issuer);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( String field0)  authorizationUrl,required TResult Function( List<AttestationPresentation> field0)  previews,required TResult Function( Organization issuer)  noPreviews,}) {final _that = this;
switch (_that) {
case IssuanceStartResult_AuthorizationUrl():
return authorizationUrl(_that.field0);case IssuanceStartResult_Previews():
return previews(_that.field0);case IssuanceStartResult_NoPreviews():
return noPreviews(_that.issuer);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( String field0)?  authorizationUrl,TResult? Function( List<AttestationPresentation> field0)?  previews,TResult? Function( Organization issuer)?  noPreviews,}) {final _that = this;
switch (_that) {
case IssuanceStartResult_AuthorizationUrl() when authorizationUrl != null:
return authorizationUrl(_that.field0);case IssuanceStartResult_Previews() when previews != null:
return previews(_that.field0);case IssuanceStartResult_NoPreviews() when noPreviews != null:
return noPreviews(_that.issuer);case _:
  return null;

}
}

}

/// @nodoc


class IssuanceStartResult_AuthorizationUrl extends IssuanceStartResult {
  const IssuanceStartResult_AuthorizationUrl(this.field0): super._();
  

 final  String field0;

/// Create a copy of IssuanceStartResult
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$IssuanceStartResult_AuthorizationUrlCopyWith<IssuanceStartResult_AuthorizationUrl> get copyWith => _$IssuanceStartResult_AuthorizationUrlCopyWithImpl<IssuanceStartResult_AuthorizationUrl>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is IssuanceStartResult_AuthorizationUrl&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'IssuanceStartResult.authorizationUrl(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $IssuanceStartResult_AuthorizationUrlCopyWith<$Res> implements $IssuanceStartResultCopyWith<$Res> {
  factory $IssuanceStartResult_AuthorizationUrlCopyWith(IssuanceStartResult_AuthorizationUrl value, $Res Function(IssuanceStartResult_AuthorizationUrl) _then) = _$IssuanceStartResult_AuthorizationUrlCopyWithImpl;
@useResult
$Res call({
 String field0
});




}
/// @nodoc
class _$IssuanceStartResult_AuthorizationUrlCopyWithImpl<$Res>
    implements $IssuanceStartResult_AuthorizationUrlCopyWith<$Res> {
  _$IssuanceStartResult_AuthorizationUrlCopyWithImpl(this._self, this._then);

  final IssuanceStartResult_AuthorizationUrl _self;
  final $Res Function(IssuanceStartResult_AuthorizationUrl) _then;

/// Create a copy of IssuanceStartResult
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(IssuanceStartResult_AuthorizationUrl(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class IssuanceStartResult_Previews extends IssuanceStartResult {
  const IssuanceStartResult_Previews( List<AttestationPresentation> field0): _field0 = field0,super._();
  

 final  List<AttestationPresentation> _field0;
 List<AttestationPresentation> get field0 {
  if (_field0 is EqualUnmodifiableListView) return _field0;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_field0);
}


/// Create a copy of IssuanceStartResult
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$IssuanceStartResult_PreviewsCopyWith<IssuanceStartResult_Previews> get copyWith => _$IssuanceStartResult_PreviewsCopyWithImpl<IssuanceStartResult_Previews>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is IssuanceStartResult_Previews&&const DeepCollectionEquality().equals(other.field0, _field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_field0));
}

@override
String toString() {
    return 'IssuanceStartResult.previews(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $IssuanceStartResult_PreviewsCopyWith<$Res> implements $IssuanceStartResultCopyWith<$Res> {
  factory $IssuanceStartResult_PreviewsCopyWith(IssuanceStartResult_Previews value, $Res Function(IssuanceStartResult_Previews) _then) = _$IssuanceStartResult_PreviewsCopyWithImpl;
@useResult
$Res call({
 List<AttestationPresentation> field0
});




}
/// @nodoc
class _$IssuanceStartResult_PreviewsCopyWithImpl<$Res>
    implements $IssuanceStartResult_PreviewsCopyWith<$Res> {
  _$IssuanceStartResult_PreviewsCopyWithImpl(this._self, this._then);

  final IssuanceStartResult_Previews _self;
  final $Res Function(IssuanceStartResult_Previews) _then;

/// Create a copy of IssuanceStartResult
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(IssuanceStartResult_Previews(
null == field0 ? _self._field0 : field0 // ignore: cast_nullable_to_non_nullable
as List<AttestationPresentation>,
  ));
}


}

/// @nodoc


class IssuanceStartResult_NoPreviews extends IssuanceStartResult {
  const IssuanceStartResult_NoPreviews({required this.issuer}): super._();
  

 final  Organization issuer;

/// Create a copy of IssuanceStartResult
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$IssuanceStartResult_NoPreviewsCopyWith<IssuanceStartResult_NoPreviews> get copyWith => _$IssuanceStartResult_NoPreviewsCopyWithImpl<IssuanceStartResult_NoPreviews>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is IssuanceStartResult_NoPreviews&&(identical(other.issuer, issuer) || other.issuer == issuer));
}


@override
int get hashCode {
    return Object.hash(runtimeType,issuer);
}

@override
String toString() {
    return 'IssuanceStartResult.noPreviews(issuer: $issuer)';
}


}

/// @nodoc
abstract mixin class $IssuanceStartResult_NoPreviewsCopyWith<$Res> implements $IssuanceStartResultCopyWith<$Res> {
  factory $IssuanceStartResult_NoPreviewsCopyWith(IssuanceStartResult_NoPreviews value, $Res Function(IssuanceStartResult_NoPreviews) _then) = _$IssuanceStartResult_NoPreviewsCopyWithImpl;
@useResult
$Res call({
 Organization issuer
});




}
/// @nodoc
class _$IssuanceStartResult_NoPreviewsCopyWithImpl<$Res>
    implements $IssuanceStartResult_NoPreviewsCopyWith<$Res> {
  _$IssuanceStartResult_NoPreviewsCopyWithImpl(this._self, this._then);

  final IssuanceStartResult_NoPreviews _self;
  final $Res Function(IssuanceStartResult_NoPreviews) _then;

/// Create a copy of IssuanceStartResult
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? issuer = null,}) {
  return _then(IssuanceStartResult_NoPreviews(
issuer: null == issuer ? _self.issuer : issuer // ignore: cast_nullable_to_non_nullable
as Organization,
  ));
}


}

// dart format on
