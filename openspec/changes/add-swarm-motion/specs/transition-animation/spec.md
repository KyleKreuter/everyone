## ADDED Requirements

### Requirement: Motion styles
The system SHALL offer the motion styles `flow` and `swarm`. The default SHALL be `flow`, the motion defined by the easing, stagger and swirl requirements. The `swarm` style SHALL ignore easing, stagger, stagger pattern and swirl.

#### Scenario: Default style
- **WHEN** the user renders without choosing a motion style
- **THEN** the system uses the flow motion

### Requirement: Swarm forces
The `swarm` style SHALL simulate the cells as particles in cell units. In every step, each cell SHALL be pulled towards its assigned position with an acceleration of `d · |d| · (0.13 · s)³ / L`, where `d` is the vector to the target, `s` the simulated time in seconds and `L` the number of cells along the longer side. Each cell SHALL be pushed away from neighbours closer than 0.95 cells and from the frame border.

#### Scenario: Cells move as a crowd
- **WHEN** a random assignment of a 24×16 grid is simulated over 60 frames
- **THEN** in frame 40 more than half of the cells have left their source position

### Requirement: Swarm alignment
In every step, each cell SHALL move its velocity 80 percent towards the mean velocity of its neighbours closer than 0.95 cells, weighted by how much closer they are.

#### Scenario: Neighbours share their velocity
- **WHEN** the swarm motion is rendered
- **THEN** neighbouring cells move in the same direction as a crowd instead of crossing each other at random

### Requirement: Swarm timing
The simulation SHALL run 60 steps per simulated second, damp velocities by 3 percent per step and limit them to 0.375 cells per step along each axis. Grids with more than 128 cells along the longer side SHALL use `ceil(L / 128)` substeps per step with the same timing relative to the grid. The motion SHALL cover 9 simulated seconds. Over the last 15 percent of the motion, positions SHALL be blended onto the assigned positions with a smoothstep weight.

#### Scenario: Cells arrive
- **WHEN** a random assignment of a 64×48 grid is simulated over 100 frames
- **THEN** at the start of the blend at least 90 percent of the cells are within 2 cells of their assigned position

### Requirement: Swarm limits
The simulation SHALL give the same positions for any number of threads. It SHALL keep the positions of all motion frames, and SHALL refuse to start when they would need more than 2 GiB.

#### Scenario: Thread count does not matter
- **WHEN** the same swarm motion is simulated with all threads and with one thread
- **THEN** all positions of all frames are identical

#### Scenario: Too much memory
- **WHEN** the positions of all motion frames would need more than 2 GiB
- **THEN** the system exits with an error that names `--cells` and `--duration`

## MODIFIED Requirements

### Requirement: Exact start and end
At time 0 every cell SHALL be at the centre of its source position. At time 1 every cell SHALL be at the centre of its assigned position. Cell centres SHALL be scaled from the cell grid to the output size. This SHALL hold for both motion styles and for every easing, stagger and swirl setting.

#### Scenario: First frame equals the source
- **WHEN** the system renders time 0 with any animation options
- **THEN** the frame is identical to the prepared source image, drawn at the output size with the rule of the still image

#### Scenario: Last frame equals the still image
- **WHEN** the system renders time 1 with any animation options
- **THEN** the frame is identical to the rearranged still image
