//! Port of `@angular/compiler/src/property_mapping.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/property_mapping.ts`

use std::sync::Arc;

use indexmap::IndexMap;

/// The name of a class property that backs an input or output declared by a directive or component.
pub type ClassPropertyName = String;

/// The name by which an input or output of a directive or component is bound in an Angular template.
pub type BindingPropertyName = String;

/// Trait implemented by entries stored in a [`ClassPropertyMapping`], corresponding to
/// `T extends InputOrOutput` in TypeScript.
pub trait PropertyMappingEntry: Clone {
    /// The name of the class property on the component or directive instance.
    fn class_property_name(&self) -> &str;

    /// The property name used to bind this input or output in an Angular template.
    fn binding_property_name(&self) -> &str;

    /// Whether the input or output is signal-based.
    fn is_signal(&self) -> bool;

    /// Constructs a non-signal entry from a class property name and binding property name
    /// (used for the string shorthand in [`ClassPropertyMapping::from_mapped_object`]).
    fn from_names(
        class_property_name: ClassPropertyName,
        binding_property_name: BindingPropertyName,
    ) -> Self;
}

/// An input or output of a directive that has both a named class property on a component
/// or directive class, as well as an Angular template property name used for binding.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputOrOutput {
    /// The name of the property on the component or directive instance for this input or output.
    pub class_property_name: ClassPropertyName,

    /// The property name used to bind this input or output in an Angular template.
    pub binding_property_name: BindingPropertyName,

    /// Whether the input or output is signal-based.
    pub is_signal: bool,
}

impl InputOrOutput {
    /// Creates a new [`InputOrOutput`] entry.
    pub fn new(
        class_property_name: impl Into<ClassPropertyName>,
        binding_property_name: impl Into<BindingPropertyName>,
        is_signal: bool,
    ) -> Self {
        Self {
            class_property_name: class_property_name.into(),
            binding_property_name: binding_property_name.into(),
            is_signal,
        }
    }
}

impl PropertyMappingEntry for InputOrOutput {
    fn class_property_name(&self) -> &str {
        &self.class_property_name
    }

    fn binding_property_name(&self) -> &str {
        &self.binding_property_name
    }

    fn is_signal(&self) -> bool {
        self.is_signal
    }

    fn from_names(
        class_property_name: ClassPropertyName,
        binding_property_name: BindingPropertyName,
    ) -> Self {
        Self {
            class_property_name,
            binding_property_name,
            is_signal: false,
        }
    }
}

/// Metadata for an `@Input()` transform function and its write type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct InputTransformMetadata {
    /// AST-free string representation of the transform write type of the input, if available.
    pub transform_type: Option<String>,

    /// Optional identifier or expression representation of the runtime transform function.
    pub transform_function: Option<String>,
}

impl InputTransformMetadata {
    /// Creates transform metadata with a transform type and optional runtime transform function.
    pub fn new(
        transform_type: Option<impl Into<String>>,
        transform_function: Option<impl Into<String>>,
    ) -> Self {
        Self {
            transform_type: transform_type.map(Into::into),
            transform_function: transform_function.map(Into::into),
        }
    }

    /// Creates transform metadata with only a write-type representation (e.g. for TCB checking).
    pub fn from_type(transform_type: impl Into<String>) -> Self {
        Self {
            transform_type: Some(transform_type.into()),
            transform_function: None,
        }
    }
}

/// Extended input binding metadata entry (corresponding to `InputMapping` / `TcbInputMapping`),
/// storing `required` status and optional [`InputTransformMetadata`] alongside [`InputOrOutput`]
/// fields.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputBindingValue {
    /// The name of the property on the component or directive instance for this input.
    pub class_property_name: ClassPropertyName,

    /// The property name used to bind this input in an Angular template.
    pub binding_property_name: BindingPropertyName,

    /// Whether the input is signal-based.
    pub is_signal: bool,

    /// Whether the input is marked `required`.
    pub required: bool,

    /// Optional transform metadata associated with this input.
    pub transform: Option<InputTransformMetadata>,
}

impl InputBindingValue {
    /// Creates a new [`InputBindingValue`].
    pub fn new(
        class_property_name: impl Into<ClassPropertyName>,
        binding_property_name: impl Into<BindingPropertyName>,
        is_signal: bool,
        required: bool,
        transform: Option<InputTransformMetadata>,
    ) -> Self {
        Self {
            class_property_name: class_property_name.into(),
            binding_property_name: binding_property_name.into(),
            is_signal,
            required,
            transform,
        }
    }

    /// Returns the transform write-type string representation, if configured.
    pub fn transform_type(&self) -> Option<&str> {
        self.transform
            .as_ref()
            .and_then(|meta| meta.transform_type.as_deref())
    }

    /// Converts this entry into its base [`InputOrOutput`] representation.
    pub fn to_input_or_output(&self) -> InputOrOutput {
        InputOrOutput {
            class_property_name: self.class_property_name.clone(),
            binding_property_name: self.binding_property_name.clone(),
            is_signal: self.is_signal,
        }
    }
}

impl PropertyMappingEntry for InputBindingValue {
    fn class_property_name(&self) -> &str {
        &self.class_property_name
    }

    fn binding_property_name(&self) -> &str {
        &self.binding_property_name
    }

    fn is_signal(&self) -> bool {
        self.is_signal
    }

    fn from_names(
        class_property_name: ClassPropertyName,
        binding_property_name: BindingPropertyName,
    ) -> Self {
        Self {
            class_property_name,
            binding_property_name,
            is_signal: false,
            required: false,
            transform: None,
        }
    }
}

/// Value accepted by [`ClassPropertyMapping::from_mapped_object`], corresponding to
/// `BindingPropertyName | T` in TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MappedPropertyValue<T = InputOrOutput> {
    /// String shorthand mapping a class property name to a binding property name (`is_signal = false`).
    BindingName(BindingPropertyName),

    /// Explicit [`PropertyMappingEntry`] value.
    Entry(T),
}

impl<T> From<String> for MappedPropertyValue<T> {
    fn from(value: String) -> Self {
        Self::BindingName(value)
    }
}

impl<T> From<&str> for MappedPropertyValue<T> {
    fn from(value: &str) -> Self {
        Self::BindingName(value.to_owned())
    }
}

impl From<InputOrOutput> for MappedPropertyValue<InputOrOutput> {
    fn from(value: InputOrOutput) -> Self {
        Self::Entry(value)
    }
}

impl From<InputBindingValue> for MappedPropertyValue<InputBindingValue> {
    fn from(value: InputBindingValue) -> Self {
        Self::Entry(value)
    }
}

/// A mapping of component property and template binding property names, for example containing the
/// inputs or outputs of a particular directive or component.
///
/// A single component property has exactly one input/output annotation (and therefore one binding
/// property name) associated with it, but the same binding property name may be shared across many
/// component property names.
///
/// Allows bidirectional querying of the mapping: looking up all inputs/outputs with a given
/// binding property name, or mapping from a specific class property to its binding property name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ClassPropertyMappingInner<T> {
    /// Mapping from class property names to the single entry for that class property.
    forward_map: IndexMap<ClassPropertyName, T>,

    /// Mapping from binding property names to one or more entries that share that name.
    reverse_map: IndexMap<BindingPropertyName, Vec<T>>,
}

/// A mapping of component property and template binding property names, for example containing the
/// inputs or outputs of a particular directive or component.
///
/// A single component property has exactly one input/output annotation (and therefore one binding
/// property name) associated with it, but the same binding property name may be shared across many
/// component property names.
///
/// Allows bidirectional querying of the mapping: looking up all inputs/outputs with a given
/// binding property name, or mapping from a specific class property to its binding property name.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassPropertyMapping<T: PropertyMappingEntry = InputOrOutput> {
    inner: Arc<ClassPropertyMappingInner<T>>,
}

impl<T: PropertyMappingEntry> Clone for ClassPropertyMapping<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T: PropertyMappingEntry> Default for ClassPropertyMapping<T> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<T: PropertyMappingEntry> ClassPropertyMapping<T> {
    fn from_forward_map(forward_map: IndexMap<ClassPropertyName, T>) -> Self {
        let reverse_map = reverse_map_from_forward_map(&forward_map);
        Self {
            inner: Arc::new(ClassPropertyMappingInner {
                forward_map,
                reverse_map,
            }),
        }
    }

    /// Construct a [`ClassPropertyMapping`] with no entries.
    pub fn empty() -> Self {
        Self::from_forward_map(IndexMap::new())
    }

    /// Construct a [`ClassPropertyMapping`] from a mapped collection of class property names
    /// to either binding property names (string shorthand, `is_signal = false`) or explicit
    /// `T` entries.
    pub fn from_mapped_object<I, K, V>(obj: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<ClassPropertyName>,
        V: Into<MappedPropertyValue<T>>,
    {
        let mut forward_map = IndexMap::new();

        for (raw_key, raw_value) in obj {
            let class_property_name = raw_key.into();
            let entry = match raw_value.into() {
                MappedPropertyValue::BindingName(binding_property_name) => {
                    // Inputs/outputs not captured via an explicit mapping value are always
                    // considered non-signal. This is the string shorthand.
                    T::from_names(class_property_name.clone(), binding_property_name)
                }
                MappedPropertyValue::Entry(value) => value,
            };
            forward_map.insert(class_property_name, entry);
        }

        Self::from_forward_map(forward_map)
    }

    /// Construct a [`ClassPropertyMapping`] directly from `(class_property_name, entry)` pairs.
    pub fn from_entries<I, K>(entries: I) -> Self
    where
        I: IntoIterator<Item = (K, T)>,
        K: Into<ClassPropertyName>,
    {
        let mut forward_map = IndexMap::new();
        for (class_property_name, entry) in entries {
            forward_map.insert(class_property_name.into(), entry);
        }
        Self::from_forward_map(forward_map)
    }

    /// Merge two mappings into one, with class properties from `b` taking precedence over class
    /// properties from `a`.
    pub fn merge(a: &Self, b: &Self) -> Self {
        if b.is_empty() {
            return a.clone();
        }
        if a.is_empty() {
            return b.clone();
        }
        let mut forward_map = a.inner.forward_map.clone();
        for (class_property_name, input_or_output) in &b.inner.forward_map {
            forward_map.insert(class_property_name.clone(), input_or_output.clone());
        }
        Self::from_forward_map(forward_map)
    }

    /// Returns the number of mapped class properties.
    pub fn len(&self) -> usize {
        self.inner.forward_map.len()
    }

    /// Returns `true` if this mapping contains no entries.
    pub fn is_empty(&self) -> bool {
        self.inner.forward_map.is_empty()
    }

    /// All class property names mapped in this mapping.
    pub fn class_property_names(&self) -> Vec<ClassPropertyName> {
        self.inner.forward_map.keys().cloned().collect()
    }

    /// All binding property names mapped in this mapping.
    pub fn binding_property_names(&self) -> Vec<BindingPropertyName> {
        self.inner.reverse_map.keys().cloned().collect()
    }

    /// Alias for [`Self::binding_property_names`] matching TypeScript's `propertyNames` getter.
    pub fn property_names(&self) -> Vec<BindingPropertyName> {
        self.binding_property_names()
    }

    /// Check whether a mapping for the given binding property name exists.
    pub fn has_binding_property_name(&self, property_name: &str) -> bool {
        self.inner.reverse_map.contains_key(property_name)
    }

    /// Lookup all entries that use this `property_name`.
    pub fn get_by_binding_property_name(&self, property_name: &str) -> Option<&[T]> {
        self.inner
            .reverse_map
            .get(property_name)
            .map(Vec::as_slice)
    }

    /// Lookup the entry associated with a `class_property_name`.
    pub fn get_by_class_property_name(&self, class_property_name: &str) -> Option<&T> {
        self.inner.forward_map.get(class_property_name)
    }

    /// Convert this mapping to a map from each class property directly to the binding property
    /// name associated with it.
    pub fn to_direct_mapped_object(&self) -> IndexMap<ClassPropertyName, BindingPropertyName> {
        let mut obj = IndexMap::with_capacity(self.inner.forward_map.len());
        for (class_property_name, input_or_output) in &self.inner.forward_map {
            obj.insert(
                class_property_name.clone(),
                input_or_output.binding_property_name().to_owned(),
            );
        }
        obj
    }

    /// Convert this mapping to a map by applying `transform` to each entry value.
    ///
    /// This format is used when mappings are serialized (for example into `.d.ts` files or
    /// `R3InputMetadata`).
    pub fn to_joint_mapped_object<O, F>(&self, mut transform: F) -> IndexMap<ClassPropertyName, O>
    where
        F: FnMut(&T) -> O,
    {
        let mut obj = IndexMap::with_capacity(self.inner.forward_map.len());
        for (class_property_name, input_or_output) in &self.inner.forward_map {
            obj.insert(class_property_name.clone(), transform(input_or_output));
        }
        obj
    }

    /// Iterate over all mapped entries in insertion order.
    pub fn iter(&self) -> PropertyMappingIter<'_, T> {
        PropertyMappingIter {
            inner: self.inner.forward_map.values(),
        }
    }
}

/// Borrowed iterator over the entries in a [`ClassPropertyMapping`].
pub struct PropertyMappingIter<'a, T> {
    inner: indexmap::map::Values<'a, ClassPropertyName, T>,
}

impl<'a, T> Iterator for PropertyMappingIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<T> ExactSizeIterator for PropertyMappingIter<'_, T> {}

/// Owned iterator over the entries in a [`ClassPropertyMapping`].
pub struct PropertyMappingIntoIter<T> {
    inner: indexmap::map::IntoValues<ClassPropertyName, T>,
}

impl<T> Iterator for PropertyMappingIntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<T> ExactSizeIterator for PropertyMappingIntoIter<T> {}

impl<'a, T: PropertyMappingEntry> IntoIterator for &'a ClassPropertyMapping<T> {
    type Item = &'a T;
    type IntoIter = PropertyMappingIter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<T: PropertyMappingEntry> IntoIterator for ClassPropertyMapping<T> {
    type Item = T;
    type IntoIter = PropertyMappingIntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        let forward_map = match Arc::try_unwrap(self.inner) {
            Ok(inner) => inner.forward_map,
            Err(arc) => arc.forward_map.clone(),
        };
        PropertyMappingIntoIter {
            inner: forward_map.into_values(),
        }
    }
}

fn reverse_map_from_forward_map<T: PropertyMappingEntry>(
    forward_map: &IndexMap<ClassPropertyName, T>,
) -> IndexMap<BindingPropertyName, Vec<T>> {
    let mut reverse_map: IndexMap<BindingPropertyName, Vec<T>> = IndexMap::new();
    for input_or_output in forward_map.values() {
        reverse_map
            .entry(input_or_output.binding_property_name().to_owned())
            .or_default()
            .push(input_or_output.clone());
    }
    reverse_map
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::{
        ClassPropertyMapping, InputBindingValue, InputOrOutput, InputTransformMetadata,
        MappedPropertyValue,
    };

    #[test]
    fn empty_mapping_has_no_entries() {
        let mapping = ClassPropertyMapping::<InputOrOutput>::empty();
        assert!(mapping.is_empty());
        assert_eq!(mapping.len(), 0);
        assert!(mapping.class_property_names().is_empty());
        assert!(mapping.binding_property_names().is_empty());
        assert!(mapping.property_names().is_empty());
        assert!(!mapping.has_binding_property_name("foo"));
        assert_eq!(mapping.get_by_binding_property_name("foo"), None);
        assert_eq!(mapping.get_by_class_property_name("foo"), None);
        assert!(mapping.to_direct_mapped_object().is_empty());
        assert_eq!(mapping.iter().count(), 0);
    }

    #[test]
    fn from_mapped_object_with_string_shorthand() {
        let mapping: ClassPropertyMapping = ClassPropertyMapping::from_mapped_object([
            ("input", "input"),
            ("otherInput", "alias"),
        ]);

        assert_eq!(mapping.len(), 2);
        assert_eq!(mapping.class_property_names(), vec!["input", "otherInput"]);
        assert_eq!(mapping.binding_property_names(), vec!["input", "alias"]);
        assert!(mapping.has_binding_property_name("input"));
        assert!(mapping.has_binding_property_name("alias"));
        assert!(!mapping.has_binding_property_name("otherInput"));

        let first = mapping.get_by_class_property_name("input").unwrap();
        assert_eq!(
            first,
            &InputOrOutput::new("input", "input", false)
        );

        let aliased = mapping.get_by_binding_property_name("alias").unwrap();
        assert_eq!(
            aliased,
            &[InputOrOutput::new("otherInput", "alias", false)]
        );

        let direct = mapping.to_direct_mapped_object();
        let expected: IndexMap<String, String> = [
            ("input".to_owned(), "input".to_owned()),
            ("otherInput".to_owned(), "alias".to_owned()),
        ]
        .into_iter()
        .collect();
        assert_eq!(direct, expected);
    }

    #[test]
    fn from_mapped_object_mixed_entries_and_shared_binding_names() {
        let mapping: ClassPropertyMapping = ClassPropertyMapping::from_mapped_object([
            (
                "firstProp",
                MappedPropertyValue::Entry(InputOrOutput::new("firstProp", "sharedAlias", true)),
            ),
            (
                "secondProp",
                MappedPropertyValue::BindingName("sharedAlias".to_owned()),
            ),
            (
                "thirdProp",
                MappedPropertyValue::Entry(InputOrOutput::new("thirdProp", "unique", false)),
            ),
        ]);

        assert_eq!(
            mapping.class_property_names(),
            vec!["firstProp", "secondProp", "thirdProp"]
        );
        assert_eq!(
            mapping.binding_property_names(),
            vec!["sharedAlias", "unique"]
        );

        let shared = mapping.get_by_binding_property_name("sharedAlias").unwrap();
        assert_eq!(
            shared,
            &[
                InputOrOutput::new("firstProp", "sharedAlias", true),
                InputOrOutput::new("secondProp", "sharedAlias", false),
            ]
        );
        assert!(mapping.get_by_class_property_name("firstProp").unwrap().is_signal);
        assert!(!mapping.get_by_class_property_name("secondProp").unwrap().is_signal);
    }

    #[test]
    fn merge_gives_precedence_to_second_mapping() {
        let a: ClassPropertyMapping =
            ClassPropertyMapping::from_mapped_object([("one", "one"), ("shared", "fromA")]);
        let b: ClassPropertyMapping = ClassPropertyMapping::from_mapped_object([
            ("shared", "fromB"),
            ("two", "twoAlias"),
        ]);

        let merged = ClassPropertyMapping::merge(&a, &b);
        assert_eq!(merged.class_property_names(), vec!["one", "shared", "two"]);
        assert_eq!(
            merged.binding_property_names(),
            vec!["one", "fromB", "twoAlias"]
        );
        assert!(!merged.has_binding_property_name("fromA"));
        assert!(merged.has_binding_property_name("fromB"));

        let expected: IndexMap<String, String> = [
            ("one".to_owned(), "one".to_owned()),
            ("shared".to_owned(), "fromB".to_owned()),
            ("two".to_owned(), "twoAlias".to_owned()),
        ]
        .into_iter()
        .collect();
        assert_eq!(merged.to_direct_mapped_object(), expected);
    }

    #[test]
    fn to_joint_mapped_object_and_iterators() {
        let mapping: ClassPropertyMapping<InputBindingValue> =
            ClassPropertyMapping::from_mapped_object([
                (
                    "count",
                    MappedPropertyValue::Entry(InputBindingValue::new(
                        "count",
                        "countAlias",
                        false,
                        true,
                        Some(InputTransformMetadata::new(
                            Some("number | string"),
                            Some("numberAttribute"),
                        )),
                    )),
                ),
                ("plain", MappedPropertyValue::from("plain")),
            ]);

        let count_entry = mapping.get_by_class_property_name("count").unwrap();
        assert!(count_entry.required);
        assert_eq!(count_entry.transform_type(), Some("number | string"));
        assert_eq!(
            count_entry.to_input_or_output(),
            InputOrOutput::new("count", "countAlias", false)
        );

        let plain_entry = mapping.get_by_class_property_name("plain").unwrap();
        assert!(!plain_entry.required);
        assert!(!plain_entry.is_signal);
        assert_eq!(plain_entry.transform_type(), None);

        let joint = mapping.to_joint_mapped_object(|val| {
            if val.class_property_name == val.binding_property_name {
                vec![val.binding_property_name.clone()]
            } else {
                vec![
                    val.binding_property_name.clone(),
                    val.class_property_name.clone(),
                ]
            }
        });
        assert_eq!(
            joint.get("count").unwrap(),
            &vec!["countAlias".to_owned(), "count".to_owned()]
        );
        assert_eq!(joint.get("plain").unwrap(), &vec!["plain".to_owned()]);

        let borrowed_names: Vec<&str> = (&mapping)
            .into_iter()
            .map(|entry| entry.class_property_name.as_str())
            .collect();
        assert_eq!(borrowed_names, vec!["count", "plain"]);

        let owned_names: Vec<String> = mapping
            .into_iter()
            .map(|entry| entry.binding_property_name)
            .collect();
        assert_eq!(owned_names, vec!["countAlias", "plain"]);
    }
}
