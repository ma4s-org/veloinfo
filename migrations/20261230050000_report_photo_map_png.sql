-- La vignette carte devient un PNG encadré (fond transparent, cadre blanc).
UPDATE report_photo
SET map_filename = regexp_replace(map_filename, '\.jpe?g$', '.png', 'i')
WHERE map_filename ~* '\.jpe?g$';
