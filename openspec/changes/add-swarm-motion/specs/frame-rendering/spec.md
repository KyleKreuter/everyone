## MODIFIED Requirements

### Requirement: Backends agree
The GPU and CPU backends SHALL produce identical frames at time 0 and time 1, and frames in between that differ in at most 0.5 percent of their pixels. This SHALL hold for the flow motion, and for positions given by the swarm motion with a cell grid smaller than the output size.

#### Scenario: Compare backends
- **WHEN** the same mapping and animation options are rendered at times 0, 0.5 and 1 with both backends
- **THEN** the frames at times 0 and 1 are identical
- **AND** the frames at time 0.5 differ in at most 0.5 percent of their pixels

#### Scenario: Compare backends on swarm frames
- **WHEN** a 40×24 cell grid is drawn at 160×96 pixels from the same swarm positions with both backends
- **THEN** the first and last frames are identical
- **AND** the frames in between differ in at most 0.5 percent of their pixels
