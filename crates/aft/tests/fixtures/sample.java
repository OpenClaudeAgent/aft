package com.example.sample;

public class SampleService {
    private static final String DEFAULT_LABEL = "primary";

    public SampleService() {
    }

    public SampleResult createResult(SampleInput input) {
        return new SampleResult(input);
    }

    private boolean hasText(SampleInput input) {
        return !input.value().isBlank();
    }
}

interface SampleInput {
    String value();
}

record SampleResult(SampleInput input) {}

enum SampleStatus {
    STARTED,
    FINISHED
}
