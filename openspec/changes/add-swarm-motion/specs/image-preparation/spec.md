## ADDED Requirements

### Requirement: Cell grid
The system SHALL accept a number of cells `N` of at least 2 along the longer side of the output. The cell grid SHALL have `N` cells along the longer side and `round(shorter × N / longer)` cells, at least 2, along the shorter side. Both images SHALL be prepared at the cell grid with the selected fit mode. Without a number of cells, or with a number of at least the longer side, the cell grid SHALL equal the output size.

#### Scenario: Full HD with 128 cells
- **WHEN** the output size is 1920×1080 and the user gives 128 cells
- **THEN** both prepared images are 128 cells wide and 72 cells high

#### Scenario: No cells given
- **WHEN** the output size is 1920×1080 and the user gives no number of cells
- **THEN** both prepared images are 1920 pixels wide and 1080 pixels high
