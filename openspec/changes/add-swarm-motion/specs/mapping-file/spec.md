## MODIFIED Requirements

### Requirement: Mapping file content
A mapping file SHALL contain the width and height of the cell grid, the colour of every prepared source cell, and the assignment from each cell position to a source cell. Without a cell grid, cells are pixels and the stored size is the output size. It SHALL NOT require the original image files to render an animation.

#### Scenario: Render without the input images
- **WHEN** the user saves a mapping, deletes the source and reference files and renders the mapping
- **THEN** the system renders the animation without an error
