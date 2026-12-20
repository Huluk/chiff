# Organ

Planned for a later version; not an `Instrument` of the first.

The organ's model goes into `chiff` (MIT). Its stops, measured on CC
BY-SA recordings, come from the optional package
[`chiff-organ`](../../crates/chiff-organ/README.md) as a value of a type
defined in `chiff`, handed to the renderer through `Data`
([measured data](../concepts.md#measured-data)); a stop asked for without
it is [`MissingData`](../errors.md#missingdata).
