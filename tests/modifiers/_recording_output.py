from pydantic import BaseModel, Field


class RecordingOutput(BaseModel):
    messages: list[str] = Field(default_factory=list)
