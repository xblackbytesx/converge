-- Website page width, per person (Settings): the full window, or centred at
-- a comfortable width.
ALTER TABLE users ADD COLUMN page_width text NOT NULL DEFAULT 'full' CHECK (page_width IN ('full', 'comfortable'));
