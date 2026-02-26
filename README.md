# byte_codec

A small derive-based serializer for variable-length network payloads.

Main derive/trait name: `ByteCodec`.

## Wire format

- The first byte is the enum discriminant (`#[repr(u8)]` + explicit discriminants in the enum).
- Variant fields are serialized in declaration order.
- Base-case serialization/deserialization is provided for types implementing zerocopy traits:
  - `IntoBytes + Immutable` for serialization
  - `TryFromBytes` for deserialization