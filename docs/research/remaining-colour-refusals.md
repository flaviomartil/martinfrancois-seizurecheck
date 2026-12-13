# The colour tags issue 15 still refuses

Audit at the state of `main` this note was written in, for
[issue 15](https://github.com/martinfrancois/seizurecheck/issues/15). The accepted tags and
their reasons are in [ADR 0075](../adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md)
and the records that narrow it: [ADR 0249](../adr/0249-map-smpte432-to-p3-d65.md),
[ADR 0260](../adr/0260-fcc-is-an-independent-matrix-with-stated-primaries.md),
[ADR 0275](../adr/0275-ycgco-uses-its-equal-depth-integer-inverse.md),
[ADR 0278](../adr/0278-cinema-white-p3-keeps-independent-colour-tags.md) and
[ADR 0279](../adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md).
This note describes what is left, in words of our own, citing the clauses. It restates no
standard text.

The source is ITU-T H.273 V4 (07/2024), whose Tables 2, 3 and 4 list the codes, with
ITU-R BT.2100 for ICtCp and the SMPTE standards named below. A decoder takes each tag as
stated or refuses it by name (ADR 0075). A refused tag gets no verdict, and the message names
the property and the tag.

## Primaries (H.273 V4, 8.1, Table 2)

| Code | Name | What the standard gives | Why there is no verdict |
| --- | --- | --- | --- |
| 4 | `bt470m` | The 1953 NTSC primaries with illuminant C. | The core describes BT.601 525-line (SMPTE 170M) instead, and no photometry constants exist for this set. Code 5, `bt470bg`, is a different set and is accepted as the BT.601 625-line primaries. |
| 8 | `film` | Generic film primaries, colour filters using illuminant C. | The core has no luminance weights or chromaticity matrix for them. |
| 10 | `smpte428` | XYZ, the primaries of a digital cinema distribution master. | XYZ is not R'G'B', and the frame model stores R'G'B' or Y'CbCr. |
| 22 | `ebu3213` | The EBU Tech. 3213-E primaries. | The core has no luminance weights or chromaticity matrix for them. |

SMPTE 431 and 432 are accepted (ADR 0278, ADR 0249). A primaries tag alone does not choose a
transfer, matrix or range; each stays independent.

## Transfer functions (H.273 V4, 8.2, Table 3)

| Code | Name | What the standard gives | Why there is no verdict |
| --- | --- | --- | --- |
| 8 | `linear` | A linear relation in normalized source-linear light. | It defines neither proportional display light nor a display luminance. [The linear-transfer audit](linear-transfer.md) covers this. |
| 9 | `log100` | A logarithmic camera curve, 100:1 density range. | A camera curve needs a scene-to-display interpretation, as linear does. |
| 10 | `log316` | A logarithmic camera curve, 100 times the square root of 10 to 1. | Same as code 9. |
| 11 | `iec61966-2-4` | The xvYCC transfer of extended-gamut Y'CbCr. | It describes a wider code domain than the SDR television display model assumes. |
| 12 | `bt1361e` | The BT.1361 extended colour gamut curve. | It has a different toe and head room from the BT.709 curve the SDR model reads. |
| 17 | `smpte428` | A 2.6 power with head room, referenced to a 48 cd/m2 white for digital cinema. | It would need its own photometric model at that white, like cinema-white P3 has for SDR and PQ (ADR 0278). |

Transfer codes 1, 4, 5, 6, 7, 13, 14, 15, 16 and 18 (BT.709; gamma 2.2; gamma 2.8;
SMPTE 170M; SMPTE 240M; sRGB; BT.2020 at 10 and 12 bits; PQ; and HLG) are accepted as
[ADR 0075](../adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md),
[ADR 0332](../adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md)
and [ADR 0279](../adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md)
record.

## Matrices (H.273 V4, 8.3, Table 4)

| Code | Name | What the standard gives | Why there is no verdict |
| --- | --- | --- | --- |
| 7 | `smpte240m` | The SMPTE 240M Y'CbCr matrix. | Its coefficients are not the BT.601 ones the core describes for matrix codes 5 and 6, and the core has no matrix variant for it. Accepting transfer and primaries code 7 does not accept this matrix. |
| 11 | `smpte2085` | Y'D'zD'x, a constant-luminance matrix for HDR. | It needs its own reconstruction curve, as matrix 10 has one (ADR 0279), and primaries. |
| 12 | `chroma-derived-nc` | Non-constant-luminance Y'CbCr whose coefficients come from the stated primaries. | The conversion takes no primaries argument, so it cannot derive them; the frame model stores only the matrix. |
| 13 | `chroma-derived-c` | Constant-luminance Y'CbCr whose coefficients come from the stated primaries. | Same as code 12, plus the reconstruction curve of matrix 10. |
| 14 | `ictcp` | ICtCp, the cone-opponent representation of ITU-R BT.2100. | It has a matrix of its own in BT.2100, defined for PQ and HLG, and no variant in the frame model. |
| 15 | `ipt-c2` | IPT-C2. | No conversion and no primaries interpretation exist in the core. |
| 16, 17 | `ycgco-re`, `ycgco-ro` | Reversible YCgCo with a bit-depth expansion. | Their components have unequal depths, which the frame model refuses; only equal-depth YCgCo is read (ADR 0275). |

Matrix codes 0 (identity for R'G'B'), 1 (BT.709), 4 (FCC), 5 and 6 (the two BT.601 tags), 8
(YCgCo), 9 (BT.2020 non-constant) and 10 (BT.2020 constant, only with transfer codes 1, 6, 14 or
15, see Combinations) are accepted.

## Combinations

A refused tag stays refused in combination unless a record says otherwise: an accepted partner
tag does not supply the model the refused one needs (ADR 0075).

* BT.2020 constant luminance (matrix 10) with a transfer outside codes 1, 6, 14 and 15: refused,
  including a missing transfer and codes 4, 5, 7, 13, 16 and 18, which other matrices accept.
  Only an explicit 1, 6, 14 or 15 selects the shared reconstruction curve this matrix needs
  before its samples reach photometry; grouping the other curves as SDR video for other matrices
  does not select it (ADR 0279).
* Cinema-white P3 (primaries 11) with HLG (transfer 18): the decoder keeps both tags, and the
  analyzer refuses before it allocates detectors, because BT.2100 defines HLG rendering for a
  BT.2020/D65 system (ADR 0278). The same primaries with SDR or PQ transfers are accepted.
* ST 428-1 as a pair (primaries 10 with transfer 17): each tag is refused separately above, for
  XYZ storage and for the missing 48 cd/m2 photometric model, and together they still get no
  verdict. Neither tag makes the other readable in the frame model.
* Chromaticity-derived matrices 12 and 13 with any stated primaries: their coefficients come
  from those primaries, which the conversion does not take, and matrix 13 also needs a
  constant-luminance reconstruction curve. Accepting matrix 10 with transfer codes 1, 6, 14 or
  15 does not accept matrix 13.
* ICtCp (matrix 14) with PQ (transfer 16) or HLG (transfer 18): accepted transfers do not rescue
  it, because the core has no ICtCp variant of its own.
* Linear (transfer 8) and logarithmic (transfers 9 and 10) with otherwise accepted primaries,
  matrix and range: still refused. No scene-to-display interpretation justifies a verdict for
  them ([linear-transfer audit](linear-transfer.md)).
* FCC without stated primaries: refused, because FCC establishes no primary set
  (ADR 0260). Accepting it would need a separately justified primary-set interpretation.
* YCgCo without stated primaries: refused, for the same reason (ADR 0275). The reversible
  variants (matrices 16 and 17) stay refused even with stated primaries, because their
  components have unequal depths.

## What a change would need

Each row is its own OpenSpec change and decision record. An accepted tag needs the standard
clause that defines its signal, a display or reconstruction model and the rule sets it applies
to, a description of behaviour outside the nominal range, and public fixtures with literal
expected values that leave every accepted sample and fixture digest as it is. No row is a
mechanical mapping of a tag to an existing variant.
