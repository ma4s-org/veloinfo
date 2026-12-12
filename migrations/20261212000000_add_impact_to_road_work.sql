-- Impact des travaux sur les déplacements à vélo.
--
-- Les sources qui publient une information d'impact la traduisent dans cette
-- colonne. Les autres gardent la valeur `unknown` : leurs travaux restent
-- affichés, faute de pouvoir savoir s'ils touchent une voie de circulation ou
-- une piste cyclable.
ALTER TABLE public.road_work
    ADD COLUMN impact text NOT NULL DEFAULT 'unknown';

ALTER TABLE public.road_work
    ADD CONSTRAINT road_work_impact_check
    CHECK (impact IN (
        'traffic',
        'bike_path',
        'blocked',
        'parking',
        'sidewalk',
        'other',
        'unknown'
    ));

COMMENT ON COLUMN public.road_work.impact IS
    'Impact sur les trajets à vélo : traffic (voie de circulation), bike_path (piste ou bande cyclable), blocked (rue fermée), parking (stationnement seulement), sidewalk (trottoir seulement), other (autre impact sans effet vélo), unknown (source sans information).';
