-- M11: the context window the admin declares per model, in tokens. Null is
-- unknown (every existing row); it is never guessed from the model name.
ALTER TABLE models ADD COLUMN context_window integer CHECK (context_window > 0);
