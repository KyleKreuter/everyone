## ADDED Requirements

### Requirement: Local refinement
After sliced optimal transport, the system SHALL swap the source pixels of two reference positions that are at most 2 pixels apart along each axis whenever the swap lowers the sum of the squared distances in colour and weighted position of the two pairs. It SHALL repeat the sweeps over all positions until no swap is made, at most 16 times. The refinement SHALL be deterministic and SHALL keep the assignment one-to-one.

#### Scenario: Refinement lowers the cost
- **WHEN** a random one-to-one assignment of two 48×32 noise images is refined
- **THEN** the summed squared distance drops by at least 20 percent
- **AND** the result is still one-to-one

#### Scenario: Refinement is stable
- **WHEN** a refined assignment is refined again
- **THEN** no position changes

## MODIFIED Requirements

### Requirement: Rearranged still image
The system SHALL produce a still image of the output size in which each cell shows the colour of the source cell assigned to it, and SHALL write it as PNG when the user asks for it. When the cell grid is smaller than the output size, every output pixel SHALL show the cell whose centre, scaled to the output size, is nearest to the pixel centre, and the lower cell index on equal distance.

#### Scenario: Still image uses only source colours
- **WHEN** the user writes the still image without a cell grid
- **THEN** the multiset of pixel colours in the still image equals the multiset of pixel colours in the prepared source image

#### Scenario: Still image with cells
- **WHEN** the output size is 64×36 and the user gives 16 cells
- **THEN** the still image is 64×36 pixels and consists of 16×9 blocks of 4×4 equal pixels
